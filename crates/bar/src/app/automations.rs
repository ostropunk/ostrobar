//! Does what the user's automations ask for when their time comes, and takes it back when the time ends. The
//! core's `automations` module decides when that is.

use super::{App, Given, read_json, write_whole};
use crate::modes;
use gtk::{gio, glib};
use gtk4 as gtk;
use jiff::{Timestamp, tz::TimeZone};
use ostrobar_compositor::Window;
use ostrobar_core::{
    Object,
    automations::{self, Event, Holds, Now, Weather},
    clock, formats,
    problem::Say,
    share::hash,
};
use ostrobar_protocol::message::{FromPill, Location, Parcel, ToPill};
use serde::{Deserialize, Serialize};
use serde_json::{Value as Json, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    rc::Rc,
    time::{Duration, Instant},
};

/// The name that the automations use when they send something to a pill.
pub const WHO: &str = "automations";
const QUIET: &str = "do-not-disturb";
/// The numbers of the automations' two questions to the pills.
const WEATHER: u64 = 1;
const EVENTS: u64 = 2;
/// How often the automations are checked, in seconds, and how soon they are checked after something has
/// changed.
const EVERY: u32 = 30;
const SOON: Duration = Duration::from_millis(300);
/// The colour temperature for `"nightLight": true`, and the lowest and highest that the screen can have, in
/// kelvin.
const WARM: u32 = 4_000;
const KELVIN: (f64, f64) = (1_000.0, 20_000.0);
const BY_HAND: &str = "by hand";
/// The settings that make an automation do something.
const DOES: [&str; 8] = ["variant", "theme", "dnd", "nightLight", "wallpaper", "set", "launch", "mode"];

#[derive(Default)]
pub struct Automations {
    applied: Applied,
    read: bool,
    /// The bar's place. None until it is known.
    place: Option<Location>,
    weather: Weather,
    events: Vec<Event>,
    /// The numbers of the questions that have been answered since they were last asked.
    answered: BTreeSet<u64>,
    /// The stamp of the automation whose mode was turned on last. Empty if none holds.
    mode: String,
    night: Night,
    /// The mistakes that have already been written to the log.
    said: BTreeSet<String>,
    /// What the automations do now, for `automations now` and for ⚙.
    now: Vec<Doing>,
    /// Whether a check is about to run.
    due: bool,
}

impl Automations {
    pub(super) fn wallpaper(&self) -> Option<String> {
        self.applied.wallpaper.clone()
    }
}

/// One thing that an automation does now.
#[derive(Debug, Clone)]
struct Doing {
    what: String,
    /// The same in the user's language, and until when. None for something that the user can see without
    /// being told.
    words: Option<String>,
    holds: Holds,
}

/// What the automations did last, each with the stamp of the start that it was done for. It is saved, so it
/// survives a restart. A start that has been dealt with isn't dealt with again, so what the user changes by
/// hand after it stays.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Applied {
    theme: String,
    /// By the type of what was sent to the pills.
    sets: BTreeMap<String, String>,
    /// By the automation's index in the list.
    launches: BTreeMap<usize, Launched>,
    /// Since when the windows of an app have been open.
    apps: BTreeMap<String, i64>,
    /// The wallpaper of the automation that holds now. It is saved so that another one isn't shown for a
    /// moment when the bar starts.
    wallpaper: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Launched {
    stamp: String,
    /// The systemd unit to stop when the automation ends.
    stop: Option<String>,
}

#[derive(Default)]
struct Night {
    /// The colour temperature that the screen was given last. None means the normal colours.
    is: Option<u32>,
    /// Whether `is` is right. At the start, the bar doesn't know what the screen is like.
    known: bool,
    busy: bool,
    /// The stamp of the start for which the user paused the night light.
    paused: Option<String>,
    /// The stamp of the automation whose night light holds now, even while it is paused.
    stamp: Option<String>,
    /// Why the night light is paused. Empty if it isn't.
    why: String,
}

fn are_on(data: &Object) -> bool {
    data.get("automationsOn") != Some(&Json::Bool(false))
}

fn time(ms: i64, twelve: bool) -> String {
    let at = Timestamp::from_millisecond(ms).unwrap_or_default().to_zoned_datetime(TimeZone::system());
    clock::said(at.hour() as u16 * 60 + at.minute() as u16, twelve)
}

/// Returns the automations in the config, or none if they are turned off.
fn all(data: &Object) -> Vec<Object> {
    let on = are_on(data);
    let all = data.get("automations").and_then(Json::as_array).into_iter().flatten().filter(|_| on);
    all.filter_map(Json::as_object).cloned().collect()
}

fn need_windows(all: &[Object]) -> bool {
    all.iter().any(|one| one.contains_key("app") || one.contains_key("nightLight"))
}

fn need_place(all: &[Object]) -> bool {
    let sun =
        |one: &Object, key: &str| one.get(key).and_then(Json::as_str).is_some_and(|at| at.contains("sun"));
    all.iter().any(|one| sun(one, "from") || sun(one, "to"))
}

/// Returns what an automation sends for a type, as the text that is sent.
fn sends(one: &Object, kind: &str) -> Option<String> {
    if kind == QUIET {
        return one.get("dnd")?.as_bool().map(|on| if on { "on" } else { "off" }.into());
    }
    match one.get("set")?.get(kind)? {
        Json::Null => None,
        Json::String(text) => Some(text.clone()),
        other => Some(other.to_string()),
    }
}

/// Returns the path of an automation's wallpaper: a picture, or a folder of pictures.
fn wallpaper(one: &Object) -> Option<String> {
    let path = one.get("wallpaper")?.as_str()?.trim();
    (!path.is_empty()).then(|| path.to_owned())
}

/// Returns the colour temperature that an automation gives the screen. 0 means that the screen stays normal.
fn kelvin(one: &Object) -> Option<u32> {
    match one.get("nightLight")? {
        Json::Bool(on) => Some(if *on { WARM } else { 0 }),
        warm => {
            let warm = warm.as_f64().filter(|warm| *warm > 0.0);
            Some(warm.map_or(0, |warm| warm.round().clamp(KELVIN.0, KELVIN.1) as u32))
        }
    }
}

impl App {
    pub(super) fn start_automations(self: &Rc<Self>) {
        let path = self.setup.borrow().folders.automations();
        self.automations.borrow_mut().applied = read_json(&path).unwrap_or_default();
        self.automations.borrow_mut().read = true;
        let this = Rc::downgrade(self);
        glib::timeout_add_seconds_local(EVERY, move || {
            let Some(this) = this.upgrade() else { return glib::ControlFlow::Break };
            this.check_automations();
            glib::ControlFlow::Continue
        });
        self.automations_soon();
    }

    /// Checks the automations in a moment, because something that they depend on may have changed.
    pub(super) fn automations_soon(self: &Rc<Self>) {
        if std::mem::replace(&mut self.automations.borrow_mut().due, true) {
            return;
        }
        let this = Rc::downgrade(self);
        glib::timeout_add_local_once(SOON, move || {
            if let Some(this) = this.upgrade() {
                this.check_automations();
            }
        });
    }

    fn all_automations(&self) -> Vec<Object> {
        all(self.setup.borrow().config.data())
    }

    pub(super) fn automations_need_windows(&self) -> bool {
        need_windows(&self.all_automations())
    }

    pub(super) fn automations_need_place(&self) -> bool {
        need_place(&self.all_automations())
    }

    pub(super) fn automations_are_at(self: &Rc<Self>, place: Option<Location>) {
        if self.automations.borrow().place != place {
            self.automations.borrow_mut().place = place;
            self.automations_soon();
        }
    }

    fn check_automations(self: &Rc<Self>) {
        self.automations.borrow_mut().due = false;
        if !self.automations.borrow().read {
            return;
        }
        let all = self.all_automations();
        let before = self.automations.borrow().applied.clone();
        self.ask_for_automations(&all);
        let now = self.automations_now(&all);
        self.say_mistakes(&all, &now);
        let words = self.automations_in_words();
        self.automations.borrow_mut().now.clear();
        self.automate_theme(&all, &now);
        self.automate_mode(&all, &now);
        self.automate_wallpaper(&all, &now);
        self.automate_sets(&all, &now);
        self.automate_launches(&all, &now);
        self.automate_night(&all, &now);
        let after = self.automations.borrow().applied.clone();
        if after != before {
            let path = self.setup.borrow().folders.automations();
            if let Err(e) = write_whole(&path, &json!(after).to_string()) {
                log::warn!("{}: can't be written: {e}", path.display());
            }
        }
        if words != self.automations_in_words() {
            self.tell_managers();
        }
    }

    /// Asks the pills for the weather and today's events, if an automation depends on them. The answers are
    /// kept for a while, so asking often costs nothing.
    fn ask_for_automations(self: &Rc<Self>, all: &[Object]) {
        let has = |keys: &[&str]| all.iter().any(|one| keys.iter().any(|key| one.contains_key(*key)));
        if has(&["weather", "forecast", "temperature"]) {
            self.ask_as_automations(WEATHER, "weather", json!({}));
        }
        if has(&["event"]) {
            let today = Timestamp::now().to_zoned_datetime(TimeZone::system()).date();
            let midnight = |day: jiff::civil::Date| {
                day.to_zoned_datetime(TimeZone::system()).map_or(0, |at| at.timestamp().as_millisecond())
            };
            let data = json!({ "from": midnight(today), "to": midnight(today.tomorrow().unwrap_or(today)) });
            self.ask_as_automations(EVENTS, "events", data);
        }
    }

    fn ask_as_automations(self: &Rc<Self>, request: u64, question: &str, data: Json) {
        self.automations.borrow_mut().answered.remove(&request);
        self.tell_as_automations(FromPill::Ask { request, question: question.into(), data });
    }

    fn tell_as_automations(self: &Rc<Self>, message: FromPill) {
        let out = self.share.borrow_mut().heard(WHO, message, Instant::now());
        self.pass(out);
    }

    /// Takes a message that is meant for the automations.
    pub(super) fn automations_hear(self: &Rc<Self>, message: ToPill) {
        match message {
            ToPill::Answer { request, answer, last, .. } => {
                let mut automations = self.automations.borrow_mut();
                let before = (automations.weather.clone(), automations.events.clone());
                let given = !answer.is_null();
                if given {
                    automations.answered.insert(request);
                }
                // If nobody answers, what was known before no longer counts.
                if given || last && !automations.answered.contains(&request) {
                    match request {
                        WEATHER => automations.weather = serde_json::from_value(answer).unwrap_or_default(),
                        _ => automations.events = serde_json::from_value(answer).unwrap_or_default(),
                    }
                }
                let changed = before != (automations.weather.clone(), automations.events.clone());
                drop(automations);
                if changed {
                    self.automations_soon();
                }
            }
            ToPill::Sent { id: None, info, .. } => log::warn!("an automation's setting wasn't taken: {info}"),
            _ => {}
        }
    }

    fn automations_now(&self, all: &[Object]) -> Now {
        let at = Timestamp::now().as_millisecond();
        let modes = self.modes.borrow();
        let mut automations = self.automations.borrow_mut();
        // Until the windows are known, every app would seem to be closed.
        if let Some(windows) = modes.windows() {
            let wanted = all.iter().map(automations::apps).filter(|apps| !apps.is_empty());
            let open = wanted.filter(|apps| {
                let apps = modes::patterns("automations", apps.iter().map(String::as_str));
                windows.iter().any(|window| modes::is_one(&apps, &window.app))
            });
            let before = std::mem::take(&mut automations.applied.apps);
            let since = |key: String| (key.clone(), before.get(&key).copied().unwrap_or(at));
            automations.applied.apps = open.map(|apps| since(automations::app_key(&apps))).collect();
        }
        Now {
            at,
            zone: TimeZone::system(),
            place: automations.place.as_ref().map(|place| (place.lat, place.lon)),
            weather: automations.weather.clone(),
            events: automations.events.clone(),
            apps: automations.applied.apps.clone(),
        }
    }

    /// Writes the mistakes in the automations to the log, each one once.
    fn say_mistakes(&self, all: &[Object], now: &Now) {
        let mut wrong = automations::mistakes(all, now);
        for (i, one) in all.iter().enumerate() {
            if !DOES.iter().any(|does| one.contains_key(*does)) {
                wrong.push(format!("{}: it does nothing: it has none of {}", i + 1, DOES.join(", ")));
            }
            let mode = one.get("mode").and_then(Json::as_str);
            if let Some(mode) = mode.filter(|mode| !self.modes.borrow().has(mode)) {
                wrong.push(format!("{}: no mode \"{mode}\"", i + 1));
            }
        }
        let mut automations = self.automations.borrow_mut();
        for one in wrong {
            if !automations.said.contains(&one) {
                log::warn!("config: automation {one}");
                automations.said.insert(one);
            }
        }
    }

    fn says_now(&self, what: String, words: Option<String>, holds: &Holds) {
        self.automations.borrow_mut().now.push(Doing { what, words, holds: holds.clone() });
    }

    fn until(&self, what: &str, holds: &Holds) -> String {
        let setup = self.setup.borrow();
        let time = time(holds.end, super::twelve(&setup, None));
        format!("{what} {}", setup.language.t("until", &[("time", Say::from(time.as_str()))]))
    }

    fn automations_in_words(&self) -> String {
        let automations = self.automations.borrow();
        automations.now.iter().filter_map(|doing| doing.words.as_deref()).collect::<Vec<_>>().join(" · ")
    }

    /// Returns what ⚙ shows: whether there are automations, whether they are turned on, and what they do now.
    pub(super) fn automations_for_managers(&self) -> Json {
        let setup = self.setup.borrow();
        let data = setup.config.data();
        let some = data.get("automations").and_then(Json::as_array).is_some_and(|all| !all.is_empty());
        json!({ "some": some, "on": are_on(data), "now": self.automations_in_words() })
    }

    /// Sets the theme when an automation's time starts. Nothing happens when it ends: the next automation
    /// says what the theme should be.
    fn automate_theme(self: &Rc<Self>, all: &[Object], now: &Now) {
        let text = |one: &Object, key: &str| one.get(key).and_then(Json::as_str).map(str::to_owned);
        let wants = |one: &Object| text(one, "theme").or_else(|| text(one, "variant"));
        let Some(holds) = automations::first(all, now, |one| wants(one).is_some()) else { return };
        let one = &all[holds.index];
        let what = wants(one).unwrap_or_default();
        let name = match text(one, "theme") {
            Some(theme) => theme,
            None => self.setup.borrow().language.t(&format!("variant.{what}"), &[]),
        };
        self.says_now(what, Some(self.until(&name, &holds)), &holds);
        if self.automations.borrow().applied.theme == holds.stamp() {
            return;
        }
        let worn = match (text(one, "theme"), text(one, "variant").as_deref()) {
            (Some(theme), _) => self.change(|setup| setup.wear(&theme), |_| String::new()),
            (None, Some(variant @ ("light" | "dark"))) => {
                self.change(|setup| setup.wear_light(variant == "light"), |_| String::new())
            }
            _ => Err("\"variant\" is \"light\" or \"dark\"".into()),
        };
        if let Err(e) = worn {
            log::warn!("config: automation {}: {e}", holds.index + 1);
        }
        self.automations.borrow_mut().applied.theme = holds.stamp();
    }

    /// Turns on an automation's mode for as long as it holds. A mode whose own windows are there goes first,
    /// and a mode that the user set by hand stays until the next start or end.
    fn automate_mode(self: &Rc<Self>, all: &[Object], now: &Now) {
        let mode = |one: &Object| one.get("mode").and_then(Json::as_str).map(str::to_owned);
        let holds = automations::first(all, now, |one| mode(one).is_some());
        let name = holds.as_ref().and_then(|holds| mode(&all[holds.index]));
        if let (Some(holds), Some(name)) = (&holds, &name) {
            self.says_now(format!("mode {name}"), None, holds);
        }
        let stamp = holds.map(|holds| holds.stamp()).unwrap_or_default();
        let before = std::mem::replace(&mut self.automations.borrow_mut().mode, stamp.clone());
        if before != stamp {
            self.in_mode(|modes| modes.automate(name));
        }
    }

    /// Shows an automation's wallpaper instead of the theme's, for as long as it holds.
    fn automate_wallpaper(self: &Rc<Self>, all: &[Object], now: &Now) {
        let holds = automations::first(all, now, |one| wallpaper(one).is_some());
        let picture = holds.as_ref().and_then(|holds| wallpaper(&all[holds.index]));
        if let (Some(holds), Some(picture)) = (&holds, &picture) {
            self.says_now(format!("wallpaper {picture}"), None, holds);
        }
        let before = std::mem::replace(&mut self.automations.borrow_mut().applied.wallpaper, picture.clone());
        if before != picture {
            self.theme_apps_soon();
        }
    }

    /// Sends settings such as do not disturb and the brightness to the pills that take them, and takes them
    /// back when the time ends.
    fn automate_sets(self: &Rc<Self>, all: &[Object], now: &Now) {
        let of = |one: &Object| one.get("set").and_then(Json::as_object).cloned().unwrap_or_default();
        let mut kinds: BTreeSet<String> =
            all.iter().flat_map(|one| of(one).into_iter().map(|(k, _)| k)).collect();
        kinds.extend(all.iter().any(|one| one.contains_key("dnd")).then(|| QUIET.into()));
        // Include what was set earlier by an automation that is gone now.
        kinds.extend(self.automations.borrow().applied.sets.keys().cloned());
        for kind in kinds {
            let holds = automations::first(all, now, |one| sends(one, &kind).is_some());
            let value = holds.as_ref().and_then(|holds| sends(&all[holds.index], &kind));
            let stamp = holds.as_ref().map(Holds::stamp);
            let takers = self.share.borrow().targets(WHO, &kind);
            if let (Some(holds), Some(value), false) = (&holds, &value, takers.is_empty()) {
                let name = match (kind.as_str(), value.as_str()) {
                    (QUIET, "on") => Some(self.setup.borrow().language.t("do_not_disturb", &[])),
                    (QUIET, _) => None,
                    _ => takers.first().map(|taker| format!("{} {value}", taker.label)),
                };
                self.says_now(format!("{kind} {value}"), name.map(|name| self.until(&name, holds)), holds);
            }
            let before = self.automations.borrow().applied.sets.get(&kind).cloned();
            // If no pill takes it now, try again at the next check.
            if before == stamp || takers.is_empty() {
                continue;
            }
            for taker in takers {
                let key = |stamp: &str| format!("{kind}|{stamp}");
                let parcel =
                    |data: String, key| Parcel { kind: kind.clone(), data, label: String::new(), key };
                if let Some(before) = before.as_deref().filter(|_| kind != QUIET) {
                    let id = format!("{WHO}:{}", hash(&key(before)));
                    self.tell_as_automations(FromPill::Withdraw { to: taker.id.clone(), id });
                }
                let parcel = match (&value, &stamp) {
                    (Some(value), Some(stamp)) => parcel(value.clone(), Some(key(stamp))),
                    _ if kind == QUIET => parcel("off".into(), None),
                    _ => continue,
                };
                self.tell_as_automations(FromPill::Send { request: 0, to: taker.id, parcel });
            }
            let sets = &mut self.automations.borrow_mut().applied.sets;
            match stamp {
                Some(stamp) => sets.insert(kind, stamp),
                None => sets.remove(&kind),
            };
        }
    }

    /// Starts each automation's program, once for each time the automation starts. It isn't started again
    /// when the bar restarts.
    fn automate_launches(&self, all: &[Object], now: &Now) {
        let line = |one: &Object| one.get("launch").and_then(Json::as_str).map(str::to_owned);
        let mut launches = std::mem::take(&mut self.automations.borrow_mut().applied.launches);
        for index in 0..all.len().max(launches.keys().last().map_or(0, |last| last + 1)) {
            let command = all.get(index).and_then(line).filter(|line| !line.trim().is_empty());
            let holds = all.get(index).filter(|_| command.is_some());
            let holds = holds.and_then(|one| automations::holds(index, one, now).ok().flatten());
            if let (Some(holds), Some(command)) = (&holds, &command) {
                self.says_now(format!("launched {command}"), None, holds);
            }
            let stamp = holds.map(|holds| holds.stamp());
            if launches.get(&index).map(|launched| &launched.stamp) == stamp.as_ref() {
                continue;
            }
            if let Some(unit) = launches.remove(&index).and_then(|launched| launched.stop) {
                super::run(&["systemctl", "--user", "stop", &unit]);
            }
            if let (Some(stamp), Some(command)) = (stamp, command) {
                let unit = format!("ostrobar-automation-{}-{}", index + 1, now.at / 1_000);
                let name = format!("--unit={unit}");
                super::run(&[
                    "systemd-run",
                    "--user",
                    // A `${…}` in the line is for the shell, not for systemd.
                    "--expand-environment=no",
                    "--quiet",
                    "--collect",
                    &name,
                    "--",
                    "sh",
                    "-c",
                    &command,
                ]);
                let stop = all[index].get("close").is_some_and(|close| *close == true).then_some(unit);
                launches.insert(index, Launched { stamp, stop });
            }
        }
        self.automations.borrow_mut().applied.launches = launches;
    }

    /// Makes the screen warmer with hyprsunset, but not while a window is shown whose colours matter.
    fn automate_night(self: &Rc<Self>, all: &[Object], now: &Now) {
        let holds = automations::first(all, now, |one| kelvin(one).is_some());
        let warm = holds.as_ref().and_then(|holds| kelvin(&all[holds.index])).filter(|warm| *warm > 0);
        let holds = holds.filter(|_| warm.is_some());
        // Wait until the windows are known. Otherwise the screen could turn warm for a moment before the
        // night light is paused.
        if warm.is_some() && self.follows.get() && self.modes.borrow().windows().is_none() {
            return;
        }
        let why = self.why_paused(holds.as_ref());
        if let (Some(holds), Some(warm)) = (&holds, warm) {
            let paused = why.as_ref().map(|why| format!(" paused ({why})")).unwrap_or_default();
            let t = |key: &str, values: &[_]| self.setup.borrow().language.t(key, values);
            let name = t("night_light", &[]);
            let words = match why.as_deref() {
                None => self.until(&name, holds),
                Some(why) => {
                    let why = if why == BY_HAND { t("by_hand", &[]) } else { why.into() };
                    format!("{name} {}", t("paused", &[("reason", Say::from(why.as_str()))]))
                }
            };
            self.says_now(format!("night light {warm}{paused}"), Some(words), holds);
        }
        let mut automations = self.automations.borrow_mut();
        let night = &mut automations.night;
        night.stamp = holds.map(|holds| holds.stamp());
        night.why = why.unwrap_or_default();
        let warm = warm.filter(|_| night.why.is_empty());
        // At the start, the screen may still be warm from before. That only matters if the user has an
        // automation with a night light.
        let uses = all.iter().any(|one| one.contains_key("nightLight"));
        if night.busy || night.is == warm && (night.known || !uses) {
            return;
        }
        night.busy = true;
        drop(automations);
        let this = self.clone();
        glib::spawn_future_local(async move {
            let done = warm_the_screen(warm).await;
            {
                let mut automations = this.automations.borrow_mut();
                automations.night.busy = false;
                if let Err(e) = &done {
                    let said = format!("the night light needs hyprsunset running: {e}");
                    if automations.said.insert(said.clone()) {
                        log::warn!("{said}");
                    }
                    return;
                }
                (automations.night.is, automations.night.known) = (warm, true);
            }
            // What the screen should be may have changed in the meantime.
            this.automations_soon();
        });
    }

    fn why_paused(&self, holds: Option<&Holds>) -> Option<String> {
        let stamp = holds?.stamp();
        if self.automations.borrow().night.paused.as_ref() == Some(&stamp) {
            return Some(BY_HAND.into());
        }
        let setup = self.setup.borrow();
        let exceptions = setup.config.data().get("nightLightExceptions");
        let apps = exceptions.and_then(|all| all.get("apps")).and_then(Json::as_array);
        let apps = apps.into_iter().flatten().filter_map(Json::as_str);
        let apps = modes::patterns("nightLightExceptions", apps);
        let covers = exceptions.and_then(|all| all.get("fullscreen")) != Some(&Json::Bool(false));
        let modes = self.modes.borrow();
        let matters = |window: &&Window| covers && window.fullscreen || modes::is_one(&apps, &window.app);
        modes.shown().find(matters).map(|window| window.app.clone())
    }

    /// Answers the commands `ostrobar automations …`.
    pub(super) fn automations_told(self: &Rc<Self>, what: &str, on: Option<bool>) -> Given {
        let stamp = self.automations.borrow().night.stamp.clone();
        let paused = self.automations.borrow().night.paused.is_some() && stamp.is_some();
        let on = match (what, on) {
            ("now", _) => return Ok(self.automations_say()),
            _ if stamp.is_none() => return Ok("no night light now".into()),
            ("pause", _) => !paused,
            ("setPause", Some(on)) => on,
            _ => paused,
        };
        if on != paused {
            self.automations.borrow_mut().night.paused = stamp.filter(|_| on);
            self.check_automations();
        }
        Ok(if on { "paused" } else { "back" }.into())
    }

    fn automations_say(self: &Rc<Self>) -> String {
        let setup = self.setup.borrow().config.data().clone();
        if setup.get("automations").and_then(Json::as_array).is_none_or(Vec::is_empty) {
            return "no automations".into();
        }
        if !are_on(&setup) {
            return "off".into();
        }
        self.check_automations();
        let twelve = super::twelve(&self.setup.borrow(), None);
        let automations = self.automations.borrow();
        let one = |Doing { what, holds, .. }: &Doing| {
            format!("{what} until {} (automation {})", time(holds.end, twelve), holds.index + 1)
        };
        let mut all: Vec<_> = automations.now.iter().map(one).collect();
        if all.is_empty() {
            all.push("no automation now".into());
        }
        let temp = automations.weather.temperature.map(|celsius| {
            let setup = self.setup.borrow();
            let units: Vec<_> =
                setup.config.data().get("units").and_then(Json::as_object).into_iter().collect();
            let fahrenheit = formats::is_fahrenheit(&units, &setup.language.locale);
            let shown = (formats::degrees(celsius, fahrenheit) * 10.0).round() / 10.0;
            format!("{shown} °{}", if fahrenheit { "F" } else { "C" })
        });
        let weather = Some(automations.weather.condition.clone()).filter(|weather| !weather.is_empty());
        let weather: Vec<_> = weather.into_iter().chain(temp).collect();
        let weather = if weather.is_empty() { String::new() } else { format!(" ({})", weather.join(", ")) };
        all.join(" · ") + &weather
    }
}

/// Sets the colour temperature of the screen, in kelvin. None gives it back its normal colours.
async fn warm_the_screen(warm: Option<u32>) -> Result<(), String> {
    let warm = warm.map(|warm| warm.to_string());
    let mut command = vec!["hyprctl", "hyprsunset"];
    match &warm {
        Some(warm) => command.extend(["temperature", warm]),
        None => command.push("identity"),
    }
    let command: Vec<_> = command.into_iter().map(std::ffi::OsStr::new).collect();
    let flags = gio::SubprocessFlags::STDOUT_PIPE | gio::SubprocessFlags::STDERR_MERGE;
    let asked = gio::Subprocess::newv(&command, flags).map_err(|e| e.message().to_owned())?;
    let (said, _) = asked.communicate_utf8_future(None).await.map_err(|e| e.message().to_owned())?;
    match said.as_deref().map(str::trim) {
        Some("ok") => Ok(()),
        said => Err(said.unwrap_or_default().to_owned()),
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    #[test]
    fn what_one_sends_and_how_warm_it_is() {
        let one = |one: Json| one.as_object().cloned().unwrap();
        let both = one(json!({ "dnd": true, "set": { "brightness": 30, "map-scheme": "dark", "x": null } }));
        assert_eq!(sends(&both, QUIET).as_deref(), Some("on"));
        assert_eq!(sends(&both, "brightness").as_deref(), Some("30"));
        assert_eq!(sends(&both, "map-scheme").as_deref(), Some("dark"));
        assert_eq!((sends(&both, "x"), sends(&one(json!({})), QUIET)), (None, None));
        let warm = |value: Json| kelvin(&one(json!({ "nightLight": value })));
        assert_eq!(warm(json!(true)), Some(WARM));
        assert_eq!(
            [json!(3500), json!(200), json!(false), json!(0)].map(warm),
            [Some(3500), Some(1000), Some(0), Some(0)]
        );
        assert_eq!(kelvin(&one(json!({}))), None);
    }
}
