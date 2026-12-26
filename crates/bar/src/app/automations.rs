//! Does what the user's automations ask for when their time comes, and takes it back when the time ends. The
//! core's `automations` module decides when that is.

use super::{App, CommandResult, read_json};
use crate::modes;
use gtk::{gio, glib};
use gtk4 as gtk;
use jiff::{Timestamp, tz::TimeZone};
use ostrobar_compositor::Window;
use ostrobar_core::{
    Object,
    automations::{self, ActiveAutomation, CurrentState, Event, Weather},
    clock, files, formats,
    problem::TextValue,
    share::hash_key,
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
pub const SENDER_NAME: &str = "automations";
const DO_NOT_DISTURB: &str = "do-not-disturb";
/// The numbers of the automations' two questions to the pills.
const WEATHER_REQUEST: u64 = 1;
const EVENTS_REQUEST: u64 = 2;
/// How often the automations are checked, in seconds, and how soon they are checked after something has
/// changed.
const CHECK_INTERVAL_SECONDS: u32 = 30;
const CHECK_DELAY: Duration = Duration::from_millis(300);
/// The colour temperature for `"nightLight": true`, and the lowest and highest that the screen can have, in
/// kelvin.
const DEFAULT_KELVIN: u32 = 4_000;
const KELVIN_RANGE: (f64, f64) = (1_000.0, 20_000.0);
const PAUSED_BY_HAND: &str = "by hand";
/// The settings that make an automation do something.
const ACTION_KEYS: [&str; 8] =
    ["variant", "theme", "doNotDisturb", "nightLight", "wallpaper", "set", "launch", "mode"];

#[derive(Default)]
pub struct Automations {
    applied: AppliedActions,
    is_loaded: bool,
    /// The bar's place. None until it is known.
    location: Option<Location>,
    weather: Weather,
    events: Vec<Event>,
    /// The numbers of the questions that have been answered since they were last asked.
    answered_requests: BTreeSet<u64>,
    /// The start id of the automation whose mode was turned on last. Empty if none holds.
    mode_start: (String, Option<String>),
    night_light: NightLight,
    /// The mistakes that have already been written to the log.
    logged_problems: BTreeSet<String>,
    /// What the automations do now, for `automations now` and for ⚙.
    active_effects: Vec<ActiveEffect>,
    /// Whether a check is about to run.
    is_check_due: bool,
}

impl Automations {
    pub(super) fn wallpaper(&self) -> Option<String> {
        self.applied.wallpaper.clone()
    }
}

/// One thing that an automation does now.
#[derive(Debug, Clone)]
struct ActiveEffect {
    description: String,
    /// The same in the user's language, and until when. None for something that the user can see without
    /// being told.
    user_text: Option<String>,
    automation: ActiveAutomation,
}

/// What the automations did last, each with the id of the start that it was done for. It is saved, so it
/// survives a restart. A start that has been dealt with isn't dealt with again, so what the user changes by
/// hand after it stays.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct AppliedActions {
    theme: String,
    /// By the type of what was sent to the pills.
    sets: BTreeMap<String, String>,
    /// By the automation's index in the list.
    launches: BTreeMap<usize, LaunchedProgram>,
    /// Since when the windows of an app have been open.
    apps: BTreeMap<String, i64>,
    /// The wallpaper of the automation that holds now. It is saved so that another one isn't shown for a
    /// moment when the bar starts.
    wallpaper: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct LaunchedProgram {
    start_id: String,
    /// The systemd unit to stop when the automation ends.
    unit_to_stop: Option<String>,
}

#[derive(Default)]
struct NightLight {
    /// The colour temperature that the screen was given last. None means the normal colours.
    kelvin: Option<u32>,
    /// Whether `kelvin` is right. At the start, the bar doesn't know what the screen is like.
    is_known: bool,
    is_changing: bool,
    /// The id of the start for which the user paused the night light.
    paused_start_id: Option<String>,
    /// The start id of the automation whose night light holds now, even while it is paused.
    current_start_id: Option<String>,
    /// Why the night light is paused. Empty if it isn't.
    pause_reason: String,
}

impl NightLight {
    /// Whether the user has paused the night light that holds now. A pause from an earlier night doesn't count.
    fn is_paused_by_hand(&self) -> bool {
        self.current_start_id.is_some() && self.paused_start_id == self.current_start_id
    }
}

fn are_automations_on(data: &Object) -> bool {
    data.get("automationsOn") != Some(&Json::Bool(false))
}

fn time_text(timestamp_ms: i64, is_12_hour: bool) -> String {
    let date_time =
        Timestamp::from_millisecond(timestamp_ms).unwrap_or_default().to_zoned_datetime(TimeZone::system());
    clock::format_time(date_time.hour() as u16 * 60 + date_time.minute() as u16, is_12_hour)
}

/// Returns the automations in the config, or none if they are turned off.
fn enabled_automations(data: &Object) -> Vec<Object> {
    let is_enabled = are_automations_on(data);
    let automation_list =
        data.get("automations").and_then(Json::as_array).into_iter().flatten().filter(|_| is_enabled);
    automation_list.filter_map(Json::as_object).cloned().collect()
}

fn need_windows(automation_list: &[Object]) -> bool {
    automation_list
        .iter()
        .any(|automation| automation.contains_key("app") || automation.contains_key("nightLight"))
}

fn need_location(automation_list: &[Object]) -> bool {
    let uses_sun = |automation: &Object, key: &str| {
        automation.get(key).and_then(Json::as_str).is_some_and(|time| time.contains("sun"))
    };
    automation_list.iter().any(|automation| uses_sun(automation, "from") || uses_sun(automation, "to"))
}

/// Returns what an automation sends for a type, as the text that is sent.
fn value_to_send(automation: &Object, kind: &str) -> Option<String> {
    if kind == DO_NOT_DISTURB {
        return automation
            .get("doNotDisturb")?
            .as_bool()
            .map(|is_on| if is_on { "on" } else { "off" }.into());
    }
    match automation.get("set")?.get(kind)? {
        Json::Null => None,
        Json::String(text) => Some(text.clone()),
        other => Some(other.to_string()),
    }
}

/// Returns the path of an automation's wallpaper: a picture, or a folder of pictures.
fn wallpaper_path(automation: &Object) -> Option<String> {
    let path = automation.get("wallpaper")?.as_str()?.trim();
    (!path.is_empty()).then(|| path.to_owned())
}

/// Returns the colour temperature that an automation gives the screen. 0 means that the screen stays normal.
fn night_light_kelvin(automation: &Object) -> Option<u32> {
    match automation.get("nightLight")? {
        Json::Bool(is_on) => Some(if *is_on { DEFAULT_KELVIN } else { 0 }),
        value => {
            let kelvin = value.as_f64().filter(|kelvin| *kelvin > 0.0);
            Some(kelvin.map_or(0, |kelvin| kelvin.round().clamp(KELVIN_RANGE.0, KELVIN_RANGE.1) as u32))
        }
    }
}

impl App {
    pub(super) fn start_automations(self: &Rc<Self>) {
        let path = self.loaded_settings.borrow().folders.automations_file();
        self.automations.borrow_mut().applied = read_json(&path).unwrap_or_default();
        self.automations.borrow_mut().is_loaded = true;
        let this = Rc::downgrade(self);
        glib::timeout_add_seconds_local(CHECK_INTERVAL_SECONDS, move || {
            let Some(this) = this.upgrade() else { return glib::ControlFlow::Break };
            this.apply_automations();
            glib::ControlFlow::Continue
        });
        self.schedule_automations();
    }

    /// Checks the automations in a moment, because something that they depend on may have changed.
    pub(super) fn schedule_automations(self: &Rc<Self>) {
        if std::mem::replace(&mut self.automations.borrow_mut().is_check_due, true) {
            return;
        }
        let this = Rc::downgrade(self);
        glib::timeout_add_local_once(CHECK_DELAY, move || {
            if let Some(this) = this.upgrade() {
                this.apply_automations();
            }
        });
    }

    fn all_automations(&self) -> Vec<Object> {
        enabled_automations(self.loaded_settings.borrow().config.all_settings())
    }

    pub(super) fn automations_need_windows(&self) -> bool {
        need_windows(&self.all_automations())
    }

    pub(super) fn automations_need_location(&self) -> bool {
        need_location(&self.all_automations())
    }

    pub(super) fn set_automations_location(self: &Rc<Self>, location: Option<Location>) {
        if self.automations.borrow().location != location {
            self.automations.borrow_mut().location = location;
            self.schedule_automations();
        }
    }

    fn apply_automations(self: &Rc<Self>) {
        self.automations.borrow_mut().is_check_due = false;
        if !self.automations.borrow().is_loaded {
            return;
        }
        let automation_list = self.all_automations();
        let before = self.automations.borrow().applied.clone();
        self.request_weather_and_events(&automation_list);
        let conditions = self.automation_conditions(&automation_list);
        self.log_mistakes(&automation_list, &conditions);
        let text_before = self.active_effects_text();
        self.automations.borrow_mut().active_effects.clear();
        self.apply_automated_theme(&automation_list, &conditions);
        self.apply_automated_mode(&automation_list, &conditions);
        self.apply_automated_wallpaper(&automation_list, &conditions);
        self.apply_automated_settings(&automation_list, &conditions);
        self.start_and_stop_automated_programs(&automation_list, &conditions);
        self.apply_automated_night_light(&automation_list, &conditions);
        let after = self.automations.borrow().applied.clone();
        if after != before {
            let path = self.loaded_settings.borrow().folders.automations_file();
            if let Err(e) = files::save(&path, json!(after).to_string()) {
                log::warn!("{}: can't be written: {e}", path.display());
            }
        }
        if text_before != self.active_effects_text() {
            self.tell_managers_of_change();
        }
    }

    /// Asks the pills for the weather and today's events, if an automation depends on them. The answers are
    /// kept for a while, so asking often costs nothing.
    fn request_weather_and_events(self: &Rc<Self>, automation_list: &[Object]) {
        let has_any = |keys: &[&str]| {
            automation_list.iter().any(|automation| keys.iter().any(|key| automation.contains_key(*key)))
        };
        if has_any(&["weather", "forecast", "temperature"]) {
            self.ask_pills_for_automations(WEATHER_REQUEST, "weather", json!({}));
        }
        if has_any(&["event"]) {
            let today = Timestamp::now().to_zoned_datetime(TimeZone::system()).date();
            let midnight = |day: jiff::civil::Date| {
                day.to_zoned_datetime(TimeZone::system()).map_or(0, |time| time.timestamp().as_millisecond())
            };
            let data = json!({ "from": midnight(today), "to": midnight(today.tomorrow().unwrap_or(today)) });
            self.ask_pills_for_automations(EVENTS_REQUEST, "events", data);
        }
    }

    fn ask_pills_for_automations(self: &Rc<Self>, request: u64, question: &str, data: Json) {
        self.automations.borrow_mut().answered_requests.remove(&request);
        self.send_automations_message(FromPill::Ask { request, question: question.into(), data });
    }

    fn send_automations_message(self: &Rc<Self>, message: FromPill) {
        let messages = self.broker.borrow_mut().handle_message(SENDER_NAME, message, Instant::now());
        self.send_broker_messages(messages);
    }

    /// Takes a message that is meant for the automations.
    pub(super) fn handle_automations_message(self: &Rc<Self>, message: ToPill) {
        match message {
            ToPill::Answer { request, answer, last, .. } => {
                let mut automations = self.automations.borrow_mut();
                let before = (automations.weather.clone(), automations.events.clone());
                let has_answer = !answer.is_null();
                if has_answer {
                    automations.answered_requests.insert(request);
                }
                // If nobody answers, what was known before no longer counts.
                if has_answer || last && !automations.answered_requests.contains(&request) {
                    match request {
                        WEATHER_REQUEST => {
                            automations.weather = serde_json::from_value(answer).unwrap_or_default()
                        }
                        _ => automations.events = serde_json::from_value(answer).unwrap_or_default(),
                    }
                }
                let has_changed = before != (automations.weather.clone(), automations.events.clone());
                drop(automations);
                if has_changed {
                    self.schedule_automations();
                }
            }
            ToPill::Sent { id: None, info, .. } => log::warn!("an automation's setting wasn't taken: {info}"),
            _ => {}
        }
    }

    fn automation_conditions(&self, automation_list: &[Object]) -> CurrentState {
        let now_ms = Timestamp::now().as_millisecond();
        let modes = self.modes.borrow();
        let mut automations = self.automations.borrow_mut();
        // Until the windows are known, every app would seem to be closed.
        if let Some(windows) = modes.windows() {
            let app_lists =
                automation_list.iter().map(automations::app_patterns).filter(|apps| !apps.is_empty());
            let open_app_lists = app_lists.filter(|apps| {
                let patterns = modes::compile_patterns("automations", apps.iter().map(String::as_str));
                windows.iter().any(|window| modes::matches_any(&patterns, &window.app_id))
            });
            let old_open_times = std::mem::take(&mut automations.applied.apps);
            let with_open_time =
                |key: String| (key.clone(), old_open_times.get(&key).copied().unwrap_or(now_ms));
            automations.applied.apps =
                open_app_lists.map(|apps| with_open_time(automations::app_key(&apps))).collect();
        }
        CurrentState {
            time: now_ms,
            time_zone: TimeZone::system(),
            location: automations.location.as_ref().map(|place| (place.lat, place.lon)),
            weather: automations.weather.clone(),
            events: automations.events.clone(),
            open_apps: automations.applied.apps.clone(),
        }
    }

    /// Writes the mistakes in the automations to the log, each one once.
    fn log_mistakes(&self, automation_list: &[Object], conditions: &CurrentState) {
        let mut mistakes = automations::problems(automation_list, conditions);
        for (i, automation) in automation_list.iter().enumerate() {
            if !ACTION_KEYS.iter().any(|key| automation.contains_key(*key)) {
                mistakes.push(format!(
                    "{}: it does nothing: it has none of {}",
                    i + 1,
                    ACTION_KEYS.join(", ")
                ));
            }
            let mode = automation.get("mode").and_then(Json::as_str);
            if let Some(mode) = mode.filter(|mode| !self.modes.borrow().has_mode(mode)) {
                mistakes.push(format!("{}: no mode \"{mode}\"", i + 1));
            }
        }
        let mut automations = self.automations.borrow_mut();
        for mistake in mistakes {
            if !automations.logged_problems.contains(&mistake) {
                log::warn!("config: automation {mistake}");
                automations.logged_problems.insert(mistake);
            }
        }
    }

    fn add_active_effect(&self, description: String, user_text: Option<String>, current: &ActiveAutomation) {
        self.automations.borrow_mut().active_effects.push(ActiveEffect {
            description,
            user_text,
            automation: current.clone(),
        });
    }

    fn until_text(&self, name: &str, current: &ActiveAutomation) -> String {
        let loaded_settings = self.loaded_settings.borrow();
        let time = time_text(current.end, super::shows_12_hour_clock(&loaded_settings, None));
        format!("{name} {}", loaded_settings.language.t("until", &[("time", TextValue::from(time.as_str()))]))
    }

    fn active_effects_text(&self) -> String {
        let automations = self.automations.borrow();
        automations
            .active_effects
            .iter()
            .filter_map(|effect| effect.user_text.as_deref())
            .collect::<Vec<_>>()
            .join(" · ")
    }

    /// Returns what ⚙ shows: whether there are automations, whether they are turned on, and what they do now.
    pub(super) fn automations_as_json(&self) -> Json {
        let loaded_settings = self.loaded_settings.borrow();
        let data = loaded_settings.config.all_settings();
        let has_automations = data
            .get("automations")
            .and_then(Json::as_array)
            .is_some_and(|automation_list| !automation_list.is_empty());
        json!({ "hasAny": has_automations, "on": are_automations_on(data), "activeEffects": self.active_effects_text() })
    }

    /// Sets the theme when an automation's time starts. Nothing happens when it ends: the next automation
    /// says what the theme should be.
    fn apply_automated_theme(self: &Rc<Self>, automation_list: &[Object], conditions: &CurrentState) {
        let text_setting =
            |automation: &Object, key: &str| automation.get(key).and_then(Json::as_str).map(str::to_owned);
        let theme_or_variant = |automation: &Object| {
            text_setting(automation, "theme").or_else(|| text_setting(automation, "variant"))
        };
        let Some(current) = automations::first_active(automation_list, conditions, |automation| {
            theme_or_variant(automation).is_some()
        }) else {
            return;
        };
        let automation = &automation_list[current.index];
        let wanted_theme = theme_or_variant(automation).unwrap_or_default();
        let name = match text_setting(automation, "theme") {
            Some(theme) => theme,
            None => self.loaded_settings.borrow().language.t(&format!("variant.{wanted_theme}"), &[]),
        };
        self.add_active_effect(wanted_theme.clone(), Some(self.until_text(&name, &current)), &current);
        // The theme is there too, because the user may have given the automation another one.
        let start_id = format!("{} {wanted_theme}", current.start_id());
        if self.automations.borrow().applied.theme == start_id {
            return;
        }
        let result = match (text_setting(automation, "theme"), text_setting(automation, "variant").as_deref())
        {
            (Some(theme), _) => self.change_loaded_settings(
                |loaded_settings| loaded_settings.choose_theme_for_now(&theme),
                |_| String::new(),
            ),
            (None, Some(variant @ ("light" | "dark"))) => self.change_loaded_settings(
                |loaded_settings| loaded_settings.choose_variant_for_now(variant == "light"),
                |_| String::new(),
            ),
            _ => Err("\"variant\" is \"light\" or \"dark\"".into()),
        };
        if let Err(e) = result {
            log::warn!("config: automation {}: {e}", current.index + 1);
        }
        self.automations.borrow_mut().applied.theme = start_id;
    }

    /// Turns on an automation's mode for as long as it holds. A mode whose own windows are there goes first,
    /// and a mode that the user set by hand stays until the next start or end.
    fn apply_automated_mode(self: &Rc<Self>, automation_list: &[Object], conditions: &CurrentState) {
        let mode_of = |automation: &Object| automation.get("mode").and_then(Json::as_str).map(str::to_owned);
        let current = automations::first_active(automation_list, conditions, |automation| {
            mode_of(automation).is_some()
        });
        let name = current.as_ref().and_then(|current| mode_of(&automation_list[current.index]));
        if let (Some(current), Some(name)) = (&current, &name) {
            self.add_active_effect(format!("mode {name}"), None, current);
        }
        // The name is there too, because the user may have given the automation another mode.
        let mode_start = (current.map(|current| current.start_id()).unwrap_or_default(), name.clone());
        let old_mode_start =
            std::mem::replace(&mut self.automations.borrow_mut().mode_start, mode_start.clone());
        if old_mode_start != mode_start {
            self.update_modes(|modes| modes.set_automation_mode(name));
        }
    }

    /// Shows an automation's wallpaper instead of the theme's, for as long as it holds.
    fn apply_automated_wallpaper(self: &Rc<Self>, automation_list: &[Object], conditions: &CurrentState) {
        let current = automations::first_active(automation_list, conditions, |automation| {
            wallpaper_path(automation).is_some()
        });
        let picture = current.as_ref().and_then(|current| wallpaper_path(&automation_list[current.index]));
        if let (Some(current), Some(picture)) = (&current, &picture) {
            self.add_active_effect(format!("wallpaper {picture}"), None, current);
        }
        let old_picture =
            std::mem::replace(&mut self.automations.borrow_mut().applied.wallpaper, picture.clone());
        if old_picture != picture {
            self.schedule_app_theming();
        }
    }

    /// Sends settings such as do not disturb and the brightness to the pills that take them, and takes them
    /// back when the time ends.
    fn apply_automated_settings(self: &Rc<Self>, automation_list: &[Object], conditions: &CurrentState) {
        let settings_of = |automation: &Object| {
            automation.get("set").and_then(Json::as_object).cloned().unwrap_or_default()
        };
        let mut kinds: BTreeSet<String> = automation_list
            .iter()
            .flat_map(|automation| settings_of(automation).into_iter().map(|(k, _)| k))
            .collect();
        kinds.extend(
            automation_list
                .iter()
                .any(|automation| automation.contains_key("doNotDisturb"))
                .then(|| DO_NOT_DISTURB.into()),
        );
        // Include what was set earlier by an automation that is gone now.
        kinds.extend(self.automations.borrow().applied.sets.keys().cloned());
        for kind in kinds {
            let current = automations::first_active(automation_list, conditions, |automation| {
                value_to_send(automation, &kind).is_some()
            });
            let value =
                current.as_ref().and_then(|current| value_to_send(&automation_list[current.index], &kind));
            // The value is there too, because the user may have given the automation another one.
            let start_id = current
                .as_ref()
                .zip(value.as_ref())
                .map(|(current, value)| format!("{} {value}", current.start_id()));
            let receivers = self.broker.borrow().receivers_for(SENDER_NAME, &kind);
            if let (Some(current), Some(value), false) = (&current, &value, receivers.is_empty()) {
                let name = match (kind.as_str(), value.as_str()) {
                    (DO_NOT_DISTURB, "on") => {
                        Some(self.loaded_settings.borrow().language.t("do_not_disturb", &[]))
                    }
                    (DO_NOT_DISTURB, _) => None,
                    _ => receivers.first().map(|receiver| format!("{} {value}", receiver.label)),
                };
                self.add_active_effect(
                    format!("{kind} {value}"),
                    name.map(|name| self.until_text(&name, current)),
                    current,
                );
            }
            let old_start_id = self.automations.borrow().applied.sets.get(&kind).cloned();
            // If no pill takes it now, try again at the next check.
            if old_start_id == start_id || receivers.is_empty() {
                continue;
            }
            for receiver in receivers {
                let parcel_key = |start_id: &str| format!("{kind}|{start_id}");
                let make_parcel =
                    |data: String, key| Parcel { kind: kind.clone(), data, label: String::new(), key };
                if let Some(old_start_id) = old_start_id.as_deref().filter(|_| kind != DO_NOT_DISTURB) {
                    let id = format!("{SENDER_NAME}:{}", hash_key(&parcel_key(old_start_id)));
                    self.send_automations_message(FromPill::Withdraw { to: receiver.id.clone(), id });
                }
                let parcel = match (&value, &start_id) {
                    (Some(value), Some(start_id)) => make_parcel(value.clone(), Some(parcel_key(start_id))),
                    _ if kind == DO_NOT_DISTURB => make_parcel("off".into(), None),
                    _ => continue,
                };
                self.send_automations_message(FromPill::Send { request: 0, to: receiver.id, parcel });
            }
            let sets = &mut self.automations.borrow_mut().applied.sets;
            match start_id {
                Some(start_id) => sets.insert(kind, start_id),
                None => sets.remove(&kind),
            };
        }
    }

    /// Starts each automation's program, once for each time the automation starts. It isn't started again
    /// when the bar restarts.
    fn start_and_stop_automated_programs(&self, automation_list: &[Object], conditions: &CurrentState) {
        let command_of =
            |automation: &Object| automation.get("launch").and_then(Json::as_str).map(str::to_owned);
        let mut launches = std::mem::take(&mut self.automations.borrow_mut().applied.launches);
        for index in 0..automation_list.len().max(launches.keys().last().map_or(0, |last| last + 1)) {
            let command =
                automation_list.get(index).and_then(command_of).filter(|line| !line.trim().is_empty());
            let automation = automation_list.get(index).filter(|_| command.is_some());
            let current = automation.and_then(|automation| {
                automations::active_automation(index, automation, conditions).ok().flatten()
            });
            if let (Some(current), Some(command)) = (&current, &command) {
                self.add_active_effect(format!("launched {command}"), None, current);
            }
            let start_id = current.map(|current| current.start_id());
            if launches.get(&index).map(|launched| &launched.start_id) == start_id.as_ref() {
                continue;
            }
            if let Some(unit) = launches.remove(&index).and_then(|launched| launched.unit_to_stop) {
                super::start_program(&["systemctl", "--user", "stop", &unit]);
            }
            if let (Some(start_id), Some(command)) = (start_id, command) {
                let unit = format!("ostrobar-automation-{}-{}", index + 1, conditions.time / 1_000);
                let unit_argument = format!("--unit={unit}");
                super::start_program(&[
                    "systemd-run",
                    "--user",
                    // A `${…}` in the line is for the shell, not for systemd.
                    "--expand-environment=no",
                    "--quiet",
                    "--collect",
                    &unit_argument,
                    "--",
                    "sh",
                    "-c",
                    &command,
                ]);
                let unit_to_stop =
                    automation_list[index].get("close").is_some_and(|close| *close == true).then_some(unit);
                launches.insert(index, LaunchedProgram { start_id, unit_to_stop });
            }
        }
        self.automations.borrow_mut().applied.launches = launches;
    }

    /// Makes the screen warmer with hyprsunset, but not while a window is shown whose colours matter.
    fn apply_automated_night_light(self: &Rc<Self>, automation_list: &[Object], conditions: &CurrentState) {
        let current = automations::first_active(automation_list, conditions, |automation| {
            night_light_kelvin(automation).is_some()
        });
        let kelvin = current
            .as_ref()
            .and_then(|current| night_light_kelvin(&automation_list[current.index]))
            .filter(|kelvin| *kelvin > 0);
        let current = current.filter(|_| kelvin.is_some());
        // Wait until the windows are known. Otherwise the screen could turn warm for a moment before the
        // night light is paused.
        if kelvin.is_some() && self.follows_windows.get() && self.modes.borrow().windows().is_none() {
            return;
        }
        let pause_reason = self.find_pause_reason(current.as_ref());
        if let (Some(current), Some(kelvin)) = (&current, kelvin) {
            let paused_text =
                pause_reason.as_ref().map(|reason| format!(" paused ({reason})")).unwrap_or_default();
            let translate = |key: &str, values: &[_]| self.loaded_settings.borrow().language.t(key, values);
            let name = translate("night_light", &[]);
            let user_text = match pause_reason.as_deref() {
                None => self.until_text(&name, current),
                Some(reason) => {
                    let reason =
                        if reason == PAUSED_BY_HAND { translate("by_hand", &[]) } else { reason.into() };
                    format!("{name} {}", translate("paused", &[("reason", TextValue::from(reason.as_str()))]))
                }
            };
            self.add_active_effect(format!("night light {kelvin}{paused_text}"), Some(user_text), current);
        }
        let mut automations = self.automations.borrow_mut();
        let night_light = &mut automations.night_light;
        night_light.current_start_id = current.map(|current| current.start_id());
        night_light.pause_reason = pause_reason.unwrap_or_default();
        let kelvin = kelvin.filter(|_| night_light.pause_reason.is_empty());
        // At the start, the screen may still be warm from before. That only matters if the user has an
        // automation with a night light.
        let uses_night_light = automation_list.iter().any(|automation| automation.contains_key("nightLight"));
        if night_light.is_changing
            || night_light.kelvin == kelvin && (night_light.is_known || !uses_night_light)
        {
            return;
        }
        night_light.is_changing = true;
        drop(automations);
        let this = self.clone();
        glib::spawn_future_local(async move {
            let result = set_screen_kelvin(kelvin).await;
            {
                let mut automations = this.automations.borrow_mut();
                automations.night_light.is_changing = false;
                if let Err(e) = &result {
                    let problem = format!("the night light needs hyprsunset running: {e}");
                    if automations.logged_problems.insert(problem.clone()) {
                        log::warn!("{problem}");
                    }
                    return;
                }
                (automations.night_light.kelvin, automations.night_light.is_known) = (kelvin, true);
            }
            // What the screen should be may have changed in the meantime.
            this.schedule_automations();
        });
    }

    fn find_pause_reason(&self, current: Option<&ActiveAutomation>) -> Option<String> {
        let start_id = current?.start_id();
        if self.automations.borrow().night_light.paused_start_id.as_ref() == Some(&start_id) {
            return Some(PAUSED_BY_HAND.into());
        }
        let loaded_settings = self.loaded_settings.borrow();
        let exceptions = loaded_settings.config.all_settings().get("nightLightExceptions");
        let apps = exceptions.and_then(|exceptions| exceptions.get("apps")).and_then(Json::as_array);
        let apps = apps.into_iter().flatten().filter_map(Json::as_str);
        let patterns = modes::compile_patterns("nightLightExceptions", apps);
        let pauses_for_fullscreen =
            exceptions.and_then(|exceptions| exceptions.get("fullscreen")) != Some(&Json::Bool(false));
        let modes = self.modes.borrow();
        let pauses_night_light = |window: &&Window| {
            pauses_for_fullscreen && window.is_fullscreen || modes::matches_any(&patterns, &window.app_id)
        };
        modes.windows_on_screen().find(pauses_night_light).map(|window| window.app_id.clone())
    }

    /// Answers the commands `ostrobar nightLight …`.
    pub(super) fn run_night_light_command(
        self: &Rc<Self>,
        command: &str,
        wants_pause: Option<bool>,
    ) -> CommandResult {
        let start_id = self.automations.borrow().night_light.current_start_id.clone();
        let is_paused = self.automations.borrow().night_light.is_paused_by_hand();
        let should_pause = match (command, wants_pause) {
            _ if start_id.is_none() => return Ok("no night light now".into()),
            ("toggle", _) => !is_paused,
            ("setPause", Some(wants_pause)) => wants_pause,
            _ => is_paused,
        };
        if should_pause != is_paused {
            self.automations.borrow_mut().night_light.paused_start_id = start_id.filter(|_| should_pause);
            self.apply_automations();
        }
        Ok(if should_pause { "night light paused" } else { "night light on" }.into())
    }

    pub(super) fn apply_and_describe_automations(self: &Rc<Self>) -> String {
        let config = self.loaded_settings.borrow().config.all_settings().clone();
        if config.get("automations").and_then(Json::as_array).is_none_or(Vec::is_empty) {
            return "no automations".into();
        }
        if !are_automations_on(&config) {
            return "off".into();
        }
        self.apply_automations();
        let is_12_hour = super::shows_12_hour_clock(&self.loaded_settings.borrow(), None);
        let automations = self.automations.borrow();
        let describe_effect = |ActiveEffect { description, automation: holds, .. }: &ActiveEffect| {
            format!(
                "{description} until {} (automation {})",
                time_text(holds.end, is_12_hour),
                holds.index + 1
            )
        };
        let mut lines: Vec<_> = automations.active_effects.iter().map(describe_effect).collect();
        if lines.is_empty() {
            lines.push("no automation now".into());
        }
        let temperature = automations.weather.temperature.map(|celsius| {
            let loaded_settings = self.loaded_settings.borrow();
            let units: Vec<_> = loaded_settings
                .config
                .all_settings()
                .get("units")
                .and_then(Json::as_object)
                .into_iter()
                .collect();
            let fahrenheit = formats::is_fahrenheit(&units, &loaded_settings.language.locale);
            let degrees = (formats::convert_celsius(celsius, fahrenheit) * 10.0).round() / 10.0;
            format!("{degrees} °{}", if fahrenheit { "F" } else { "C" })
        });
        let condition = Some(automations.weather.condition.clone()).filter(|condition| !condition.is_empty());
        let weather_parts: Vec<_> = condition.into_iter().chain(temperature).collect();
        let weather_text =
            if weather_parts.is_empty() { String::new() } else { format!(" ({})", weather_parts.join(", ")) };
        lines.join(" · ") + &weather_text
    }
}

/// Sets the colour temperature of the screen, in kelvin. None gives it back its normal colours.
async fn set_screen_kelvin(kelvin: Option<u32>) -> Result<(), String> {
    let kelvin_text = kelvin.map(|kelvin| kelvin.to_string());
    let mut command = vec!["hyprctl", "hyprsunset"];
    match &kelvin_text {
        Some(kelvin_text) => command.extend(["temperature", kelvin_text]),
        None => command.push("identity"),
    }
    let command: Vec<_> = command.into_iter().map(std::ffi::OsStr::new).collect();
    let flags = gio::SubprocessFlags::STDOUT_PIPE | gio::SubprocessFlags::STDERR_MERGE;
    let process = gio::Subprocess::newv(&command, flags).map_err(|e| e.message().to_owned())?;
    let (output, _) = process.communicate_utf8_future(None).await.map_err(|e| e.message().to_owned())?;
    match output.as_deref().map(str::trim) {
        Some("ok") => Ok(()),
        output => Err(output.unwrap_or_default().to_owned()),
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    #[test]
    fn a_pause_is_only_for_the_night_when_it_was_made() {
        let night_light = |paused: Option<&str>, current: Option<&str>| NightLight {
            paused_start_id: paused.map(Into::into),
            current_start_id: current.map(Into::into),
            ..NightLight::default()
        };
        assert!(night_light(Some("friday"), Some("friday")).is_paused_by_hand());
        assert!(!night_light(Some("friday"), Some("saturday")).is_paused_by_hand());
        assert!(
            !night_light(None, None).is_paused_by_hand()
                && !night_light(None, Some("friday")).is_paused_by_hand()
        );
    }

    #[test]
    fn an_automation_has_values_and_a_color_temperature() {
        let object = |value: Json| value.as_object().cloned().unwrap();
        let automation = object(
            json!({ "doNotDisturb": true, "set": { "brightness": 30, "map-scheme": "dark", "x": null } }),
        );
        assert_eq!(value_to_send(&automation, DO_NOT_DISTURB).as_deref(), Some("on"));
        assert_eq!(value_to_send(&automation, "brightness").as_deref(), Some("30"));
        assert_eq!(value_to_send(&automation, "map-scheme").as_deref(), Some("dark"));
        assert_eq!(
            (value_to_send(&automation, "x"), value_to_send(&object(json!({})), DO_NOT_DISTURB)),
            (None, None)
        );
        let kelvin_for = |value: Json| night_light_kelvin(&object(json!({ "nightLight": value })));
        assert_eq!(kelvin_for(json!(true)), Some(DEFAULT_KELVIN));
        assert_eq!(
            [json!(3500), json!(200), json!(false), json!(0)].map(kelvin_for),
            [Some(3500), Some(1000), Some(0), Some(0)]
        );
        assert_eq!(night_light_kelvin(&object(json!({}))), None);
    }
}
