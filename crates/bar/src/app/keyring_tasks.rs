//! What is kept in the keyring: where the bar is, where the user lives, and the pills' own secret settings.
//! The bar's place is read, told to the pills that need it, and changed here.

use super::{App, CommandResult, ResultHandler, edit};
use gtk::{gio, glib};
use gtk4 as gtk;
use ostrobar_core::{
    Object,
    keyring::{self, KeyringError},
    location::{self, LocationKind, LocationSetting, Locations},
    pill_settings::{self, ActiveEntry},
};
use ostrobar_protocol::message::{ElementValue, Location, SaveOutcome, ToPill};
use serde_json::{Value as Json, json};
use std::{rc::Rc, time::Duration};

const KEYRING_LOCKED: &str = "the keyring wasn't unlocked: nothing's changed";
const SAVED_IN_KEYRING: &str = "saved in the keyring";
const SAVED_IN_CONFIG: &str = "kept in config.json as text: there's no keyring";
/// How soon after the user did something in a pill's card that pill may move the bar.
const MOVE_TIME_LIMIT: Duration = Duration::from_secs(5);
/// How long to wait after a signal from the keyring before looking at it, so that it has finished what it is
/// doing.
const KEYRING_CHECK_DELAY: Duration = Duration::from_millis(300);
const KEYRING_NOT_RUNNING: &str = "the keyring your places are in isn't running: nothing's changed";

/// What can be done with the places and the secrets.
#[derive(Debug, Clone, PartialEq)]
pub enum KeyringTask {
    ReadLocation(LocationKind),
    SetLocation(LocationKind, Location),
    ClearHome,
    /// Whether the bar's place is the user's home.
    SetAtHome(bool),
    /// Moves the places that are written in the config into the keyring.
    MoveIntoKeyring,
    /// Forgets the places, and whatever else the bar and its pills keep about the user.
    ForgetUserData,
    /// Saves one of a pill's own settings as a secret. An empty secret removes it.
    SaveSecret {
        pill: String,
        instance: String,
        setting: String,
        value: ElementValue,
    },
    RemoveSecret {
        pill: String,
        setting: String,
    },
}

impl KeyringTask {
    /// Reads the words after `ostrobar location`.
    pub fn from_words(words: &[&str]) -> Option<Self> {
        let parse_location = |name: &str, lat: &str, lon: &str| {
            location::rounded_location(name, lat.parse().ok()?, lon.parse().ok()?)
        };
        match *words {
            ["get"] => Some(Self::ReadLocation(LocationKind::Bar)),
            ["getHome"] => Some(Self::ReadLocation(LocationKind::Home)),
            ["set", name, lat, lon] => {
                Some(Self::SetLocation(LocationKind::Bar, parse_location(name, lat, lon)?))
            }
            ["setHome", name, lat, lon] => {
                Some(Self::SetLocation(LocationKind::Home, parse_location(name, lat, lon)?))
            }
            ["clearHome"] => Some(Self::ClearHome),
            ["setAtHome", is_at_home] => Some(Self::SetAtHome(is_at_home.parse().ok()?)),
            _ => None,
        }
    }

    /// Returns the task that a pill that manages the bar asks for. Such a pill can never ask for one that
    /// says where the places are.
    pub fn from_manager(command: &str, data: &Json) -> Option<Self> {
        match command {
            "location" if data == "intoKeyring" => Some(Self::MoveIntoKeyring),
            "location" => Some(Self::SetAtHome(data.get("atHome")?.as_bool()?)),
            "forgetUser" => Some(Self::ForgetUserData),
            _ => None,
        }
    }
}

impl App {
    pub(super) fn update_location_need(self: &Rc<Self>, pill: &str, needs: &[String]) {
        for need in needs.iter().filter(|n| *n != "location") {
            log::warn!("{pill}: needs \"{need}\", which this bar doesn't have");
        }
        if !needs.iter().any(|n| n == "location") {
            self.told_locations.borrow_mut().remove(pill);
            return;
        }
        // A pill that says hello again may have restarted, so it hasn't been told yet.
        if self.told_locations.borrow_mut().insert(pill.into(), None).is_none() {
            log::info!("{pill}: is told where the bar is");
        }
        self.send_location();
    }

    /// Tells the pills that need it where the bar is, as soon as that is known and each time it changes. What
    /// is in the keyring is read only once, when the first such pill comes.
    pub(super) fn send_location(self: &Rc<Self>) {
        let automations_need_it = self.automations_need_location();
        if self.told_locations.borrow().is_empty() && !automations_need_it {
            return;
        }
        let loaded_settings = self.loaded_settings.borrow();
        let places = Locations::new(loaded_settings.config.all_settings());
        let needed_kinds = places.kinds_in_keyring();
        let mut known_locations = self.known_locations.borrow_mut();
        known_locations.retain(|kind, _| needed_kinds.contains(kind));
        for kind in needed_kinds {
            known_locations.entry(kind).or_insert_with(|| {
                self.read_location(kind);
                None
            });
        }
        if known_locations.values().any(Option::is_none) {
            return;
        }
        let location = places.location_for_pills(&loaded_settings.language.t("home", &[]), |kind| {
            known_locations.get(&kind).cloned().flatten().flatten()
        });
        for (pill, told_location) in self.told_locations.borrow_mut().iter_mut() {
            if told_location.as_ref() != Some(&location) {
                self.hub.borrow().send(pill, ToPill::Location { location: location.clone() });
                *told_location = Some(location.clone());
            }
        }
        drop((loaded_settings, known_locations));
        if automations_need_it {
            self.set_automations_location(location);
        }
    }

    /// Hides the user's home in what one pill sends another, so that it says no more about it than the bar
    /// itself does.
    pub(super) fn hide_home(&self, message: &mut ToPill) {
        let known_locations = self.known_locations.borrow();
        let find_location = |kind| known_locations.get(&kind).cloned().flatten().flatten();
        let loaded_settings = self.loaded_settings.borrow();
        Locations::new(loaded_settings.config.all_settings()).hide_home_in_message(
            &loaded_settings.language.t("home", &[]),
            message,
            find_location,
        );
    }

    /// Counts one more wait for the keyring, and makes room for its window. The user may be asked to unlock
    /// the keyring there, but a pinned card has the keyboard and the pointer on every screen, so they
    /// couldn't answer.
    async fn begin_keyring_wait(&self) {
        // A keyring that is already unlocked asks nothing, so the card can keep the keyboard.
        let is_locked = gio::spawn_blocking(|| !keyring::is_unlocked()).await.unwrap_or(true);
        self.keyring_wait_count.set(self.keyring_wait_count.get() + 1);
        if is_locked {
            self.bar_windows.borrow().values().for_each(|window| window.set_input_yielded(true));
        }
    }

    fn end_keyring_wait(&self) {
        self.keyring_wait_count.set(self.keyring_wait_count.get().saturating_sub(1));
        if self.keyring_wait_count.get() == 0 {
            self.bar_windows
                .borrow()
                .values()
                .filter(|window| window.bar.has_yielded_input())
                .for_each(|window| window.set_input_yielded(false));
        }
    }

    /// Reads the places again when a keyring starts after the bar, as KeePassXC does at login, or when one is
    /// unlocked.
    pub(super) fn watch_keyring(self: &Rc<Self>) {
        let (app_on_start, app_on_stop) = (Rc::downgrade(self), Rc::downgrade(self));
        let _ = gio::bus_watch_name(
            gio::BusType::Session,
            "org.freedesktop.secrets",
            gio::BusNameWatcherFlags::NONE,
            move |_, _, _| {
                let Some(this) = app_on_start.upgrade() else { return };
                let (start_count, is_running) = this.keyring_start_count_and_running.get();
                if !is_running {
                    this.keyring_start_count_and_running.set((start_count + 1, true));
                    this.retry_missing_locations();
                }
            },
            move |_, _| {
                if let Some(this) = app_on_stop.upgrade() {
                    this.keyring_start_count_and_running
                        .set((this.keyring_start_count_and_running.get().0, false));
                    this.was_keyring_unlocked.set(false);
                }
            },
        );
        // Keyrings differ in which signal they send when they are unlocked, so the bar looks after every
        // signal.
        let (this, app_for_first_check) = (Rc::downgrade(self), Rc::downgrade(self));
        glib::spawn_future_local(async move {
            let Ok(bus) = gio::bus_get_future(gio::BusType::Session).await else { return };
            let subscription = bus.subscribe_to_signal(
                Some("org.freedesktop.secrets"),
                None,
                None,
                None,
                None,
                gio::DBusSignalFlags::NONE,
                move |_| {
                    if let Some(this) = this.upgrade() {
                        this.schedule_keyring_check();
                    }
                },
            );
            // If this were dropped, the signals would stop. They are needed for as long as the bar runs.
            std::mem::forget(subscription);
            // There may be places that the bar before this one couldn't read.
            if let Some(this) = app_for_first_check.upgrade() {
                this.schedule_keyring_check();
            }
        });
    }

    /// Reads the places that couldn't be read earlier, because the user may have unlocked the keyring after
    /// the bar stopped waiting. The user isn't asked anything.
    ///
    /// This happens once each time the keyring is unlocked: a place that isn't in it won't be there a moment
    /// later either.
    fn schedule_keyring_check(self: &Rc<Self>) {
        let is_any_missing = self.known_locations.borrow().values().any(|location| *location == Some(None));
        if !is_any_missing || self.is_keyring_check_due.replace(true) {
            return;
        }
        let this = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            // The keyring sends several signals at once, and may not be done with everything yet.
            glib::timeout_future(KEYRING_CHECK_DELAY).await;
            if let Some(this) = this.upgrade() {
                this.is_keyring_check_due.set(false);
            }
            let is_open = gio::spawn_blocking(keyring::is_unlocked).await.unwrap_or(false);
            let Some(this) = this.upgrade() else { return };
            if !this.was_keyring_unlocked.replace(is_open) && is_open {
                this.retry_missing_locations();
            }
        });
    }

    /// Whether something is being read from the keyring or changed in it.
    pub(super) fn is_using_keyring(&self) -> bool {
        !self.keyring_tasks.borrow().is_empty() || self.known_locations.borrow().values().any(Option::is_none)
    }

    /// Returns the known places as JSON for the bar that replaces this one, so that the user isn't asked to
    /// unlock the keyring again.
    ///
    /// A place that couldn't be read is included as null. The new bar then asks for it when a card needs it,
    /// see [`Self::retry_location_for`], and not at the start.
    pub(super) fn known_locations_as_json(&self) -> String {
        let known_locations = self.known_locations.borrow();
        let entries = known_locations
            .iter()
            .filter_map(|(kind, location)| Some((kind.setting_name().into(), json!(location.as_ref()?))));
        Json::Object(entries.collect()).to_string()
    }

    /// Takes over the places that the last bar knew.
    pub(super) fn take_over_locations(&self, known_json: &str) {
        let Ok(known_by_key) = serde_json::from_str::<Object>(known_json) else { return };
        let known_locations = LocationKind::ALL.into_iter().filter_map(|kind| {
            let location = serde_json::from_value(known_by_key.get(kind.setting_name())?.clone()).ok()?;
            Some((kind, Some(location)))
        });
        self.known_locations.borrow_mut().extend(known_locations);
    }

    fn retry_missing_locations(self: &Rc<Self>) {
        self.known_locations.borrow_mut().retain(|_, location| *location != Some(None));
        self.send_location();
    }

    fn read_location(self: &Rc<Self>, kind: LocationKind) {
        let this = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            // This may take a while, because the user may have to unlock the keyring.
            if let Some(this) = this.upgrade() {
                this.begin_keyring_wait().await;
            }
            let start_count = this.upgrade().map(|this| this.keyring_start_count_and_running.get().0);
            let read_result = gio::spawn_blocking(move || kind.load_from_keyring()).await.unwrap_or(Ok(None));
            let Some(this) = this.upgrade() else { return };
            // If the keyring is unlocked and the place still can't be read, this keeps the bar from reading
            // it over and over.
            this.was_keyring_unlocked.set(this.was_keyring_unlocked.get() || read_result.is_ok());
            let is_locked = read_result.is_err();
            let location = read_result.ok().flatten();
            this.end_keyring_wait();
            if location.is_none() {
                log::warn!("the place isn't in the keyring, or the keyring wasn't unlocked");
            }
            // If a keyring started while the place was being read, it is worth another try.
            let can_retry =
                location.is_none() && Some(this.keyring_start_count_and_running.get().0) != start_count;
            let mut known_locations = this.known_locations.borrow_mut();
            // Keep the place if it was set in the meantime.
            if known_locations.get(&kind) == Some(&None) {
                if can_retry {
                    known_locations.remove(&kind)
                } else {
                    known_locations.insert(kind, Some(location))
                };
            }
            drop(known_locations);
            this.send_location();
            // The keyring may have been unlocked just as the bar stopped waiting.
            if is_locked {
                this.schedule_keyring_check();
            }
        });
    }

    /// Tries the keyring again when the user opens the card of a pill that couldn't be told where the bar is.
    /// The user may unlock it now.
    pub(super) fn retry_location_for(self: &Rc<Self>, pill: &str) {
        if self.told_locations.borrow().get(pill).is_some_and(|told_location| *told_location == Some(None)) {
            self.retry_missing_locations();
        }
    }

    // ── changing them ──

    /// Moves the bar to a place that the user chose in a pill's card. Each thing the user does there allows a
    /// single move, so a faulty pill can't move the bar by itself or again and again.
    pub(super) fn set_bar_location_for_pill(self: &Rc<Self>, pill: &str, request: u64, location: &Location) {
        let was_just_used = self
            .card_used_at
            .borrow_mut()
            .remove(pill)
            .is_some_and(|used_at| used_at.elapsed() < MOVE_TIME_LIMIT);
        let valid_location = location::rounded_location(&location.name, location.lat, location.lon);
        match valid_location.filter(|_| was_just_used && self.told_locations.borrow().contains_key(pill)) {
            Some(valid_location) => self.run_task_for_pill(
                pill,
                request,
                KeyringTask::SetLocation(LocationKind::Bar, valid_location),
            ),
            None => {
                log::warn!(
                    "{pill}: may not change the bar's location: only to a place, right after its card was used"
                );
                self.hub.borrow().send(pill, ToPill::Saved { request, outcome: SaveOutcome::Refused });
            }
        }
    }

    /// Carries out a task for a pill, and tells it the result.
    pub(super) fn run_task_for_pill(self: &Rc<Self>, pill: &str, request: u64, task: KeyringTask) {
        let (this, pill_name) = (Rc::downgrade(self), pill.to_owned());
        let send_result = move |result: CommandResult| {
            let Some(this) = this.upgrade() else { return };
            // The pill gets the new place before the result.
            this.send_location();
            this.hub.borrow().send(&pill_name, ToPill::Saved { request, outcome: save_outcome(&result) });
        };
        self.add_task(task, Box::new(send_result));
    }

    /// Removes the pill's secrets from the keyring when their settings are taken out of the config. A secret
    /// that another entry of the pill still uses stays.
    pub(super) fn remove_unused_secrets(self: &Rc<Self>, entry: &ActiveEntry, change: &Object) {
        for (key, _) in
            change.iter().filter(|(key, value)| value.is_null() && is_in_keyring(&entry.entry_settings, key))
        {
            if !self.is_used_by_other_entry(&entry.pill, &entry.instance, key) {
                let task = KeyringTask::RemoveSecret { pill: entry.pill.clone(), setting: key.clone() };
                self.add_task(
                    task,
                    Box::new(|result| _ = result.inspect_err(|problem| log::warn!("{problem}"))),
                );
            }
        }
    }

    /// Whether another entry of the pill has this secret in the keyring. They all share it.
    fn is_used_by_other_entry(&self, pill: &str, instance: &str, setting: &str) -> bool {
        self.active_pills().iter().any(|other| {
            other.pill == pill && other.instance != instance && is_in_keyring(&other.entry_settings, setting)
        })
    }

    /// Carries out the tasks one after the other. If two ran at the same time, the one that finished last
    /// would win, not the one that was asked for last.
    pub(super) fn add_task(self: &Rc<Self>, task: KeyringTask, answer: ResultHandler) {
        self.keyring_tasks.borrow_mut().push_back((task, answer));
        if self.keyring_tasks.borrow().len() > 1 {
            return;
        }
        let this = self.clone();
        glib::spawn_future_local(async move {
            loop {
                let Some(task) = this.keyring_tasks.borrow().front().map(|(task, _)| task.clone()) else {
                    return;
                };
                this.begin_keyring_wait().await;
                let result = this.run_task(task).await;
                this.end_keyring_wait();
                // The next task needs the config that this one wrote, and so does whoever asked.
                while this.is_settings_read_due.get() {
                    glib::timeout_future(Duration::from_millis(5)).await;
                }
                // The task stays first in the queue until it is done, so that the next one waits.
                let finished_task = this.keyring_tasks.borrow_mut().pop_front();
                if let Some((_, answer)) = finished_task {
                    answer(result);
                }
            }
        });
    }

    async fn run_task(self: &Rc<Self>, task: KeyringTask) -> CommandResult {
        let is_at_home = self.with_locations(|places| places.bar_location_kind() == LocationKind::Home);
        match task {
            KeyringTask::ReadLocation(kind) => {
                let kind = if kind == LocationKind::Bar {
                    self.with_locations(|places| places.bar_location_kind())
                } else {
                    kind
                };
                let location = self.find_location(kind).await?;
                Ok(location.map(|p| format!("{} {} {}", p.name, p.lat, p.lon)).unwrap_or_default())
            }
            KeyringTask::SetLocation(kind, location) => self.save_location(kind, location).await,
            KeyringTask::SetAtHome(wants_home) if wants_home == is_at_home => Ok(String::new()),
            KeyringTask::SetAtHome(true) => {
                if self.with_locations(|places| places.setting(LocationKind::Home) == LocationSetting::NotSet)
                {
                    return Err("there's no home yet (ostrobar location setHome)".into());
                }
                // The place is then kept only once, as the user's home.
                self.remove_location(LocationKind::Bar).await?;
                self.write_location_setting(LocationKind::Bar, Some(json!("home")))?;
                Ok(String::new())
            }
            // The bar gets a place of its own again. It starts as the home's place, and can be changed later.
            KeyringTask::SetAtHome(false) => match self.find_location(LocationKind::Home).await? {
                Some(home) => self.save_location(LocationKind::Bar, home).await,
                None => self.write_location_setting(LocationKind::Bar, None).map(|()| String::new()),
            },
            KeyringTask::ClearHome => {
                // The bar stays where it was.
                if is_at_home && let Some(home) = self.find_location(LocationKind::Home).await? {
                    self.save_location(LocationKind::Bar, home).await?;
                }
                self.remove_location(LocationKind::Home).await?;
                self.write_location_setting(LocationKind::Home, None)?;
                Ok(String::new())
            }
            KeyringTask::MoveIntoKeyring => {
                let mut answer = String::new();
                for kind in LocationKind::ALL {
                    // Only what the user wrote is moved, not the default config's place.
                    let written_location =
                        Locations::new(self.loaded_settings.borrow().config.user_settings()).setting(kind);
                    if let LocationSetting::InConfig(location) = written_location {
                        answer = self.save_location(kind, location).await?;
                    }
                }
                Ok(answer)
            }
            KeyringTask::ForgetUserData => self.forget_user_data().await,
            KeyringTask::SaveSecret { pill, instance, setting, value } => {
                let ElementValue::Secret { secret } = value else { return Err("it isn't a secret".into()) };
                // Check this before anything is kept.
                let is_on_bar = self.active_pills().iter().any(|p| p.pill == pill && p.instance == instance);
                if !is_on_bar || !self.secret_settings(&pill).contains(&setting) {
                    return Err(format!("{pill} has no secret \"{setting}\""));
                }
                let (service, account) = (keyring_service(&pill), setting.clone());
                let (value, answer) = if secret.is_empty() {
                    if !self.is_used_by_other_entry(&pill, &instance, &setting) {
                        self.remove_from_keyring(move || {
                            keyring::remove_secret(&service, &account, keyring::UNLOCK_TIME_LIMIT_SECONDS)
                        })
                        .await?;
                    }
                    (Json::Null, "")
                } else {
                    let (plain_value, label) = (json!(secret), format!("ostrobar: {pill}, {setting}"));
                    let time_limit = keyring::UNLOCK_TIME_LIMIT_SECONDS;
                    match self
                        .save_in_keyring(move || {
                            keyring::save_secret(&service, &account, &label, &secret, time_limit)
                        })
                        .await?
                    {
                        true => (json!("keyring"), SAVED_IN_KEYRING),
                        false => (plain_value, SAVED_IN_CONFIG),
                    }
                };
                self.save_setting(&pill, &instance, &setting, value)?;
                Ok(answer.into())
            }
            KeyringTask::RemoveSecret { pill, setting } => {
                let service = keyring_service(&pill);
                self.remove_from_keyring(move || {
                    keyring::remove_secret(&service, &setting, keyring::UNLOCK_TIME_LIMIT_SECONDS)
                })
                .await?;
                Ok(String::new())
            }
        }
    }

    fn secret_settings(&self, pill: &str) -> Vec<String> {
        pill_settings::secret_settings(&self.loaded_settings.borrow().folders, pill)
    }

    fn with_locations<T>(&self, read: impl FnOnce(Locations) -> T) -> T {
        read(Locations::new(self.loaded_settings.borrow().config.all_settings()))
    }

    async fn find_location(&self, kind: LocationKind) -> Result<Option<Location>, String> {
        match self.with_locations(|places| places.setting(kind)) {
            LocationSetting::InConfig(location) => return Ok(Some(location)),
            LocationSetting::NotSet => return Ok(None),
            LocationSetting::InKeyring => {}
        }
        let known_location = self.known_locations.borrow().get(&kind).cloned().flatten().flatten();
        if known_location.is_some() {
            return Ok(known_location);
        }
        let location =
            gio::spawn_blocking(move || kind.load_from_keyring().ok().flatten()).await.ok().flatten();
        location.map(Some).ok_or_else(|| "it isn't in the keyring, or the keyring wasn't unlocked".into())
    }

    /// Saves a place in the keyring, or in the config if there is no keyring.
    async fn save_location(self: &Rc<Self>, kind: LocationKind, location: Location) -> CommandResult {
        let location_clone = location.clone();
        if self.save_in_keyring(move || kind.save_to_keyring(&location_clone)).await? {
            self.known_locations.borrow_mut().insert(kind, Some(Some(location)));
            self.write_location_setting(kind, Some(json!("keyring")))?;
            Ok(SAVED_IN_KEYRING.into())
        } else {
            self.write_location_setting(kind, Some(location::location_json(&location)))?;
            Ok(SAVED_IN_CONFIG.into())
        }
    }

    async fn remove_location(&self, kind: LocationKind) -> Result<(), String> {
        self.remove_from_keyring(move || kind.remove_from_keyring()).await
    }

    /// Runs `save`, which saves something in the keyring. Returns false if there is no keyring.
    ///
    /// If the user keeps the keyring locked, it returns an error, because something that should be a secret
    /// must not be written to the config instead.
    async fn save_in_keyring(
        &self,
        save: impl FnOnce() -> Result<(), KeyringError> + Send + 'static,
    ) -> Result<bool, String> {
        match gio::spawn_blocking(save).await.unwrap_or(Err(KeyringError::NotUnlocked)) {
            Ok(()) => Ok(true),
            Err(KeyringError::NoKeyring) if self.has_keyring() => Err(KEYRING_NOT_RUNNING.into()),
            Err(KeyringError::NoKeyring) => Ok(false),
            Err(KeyringError::NotUnlocked) => Err(KEYRING_LOCKED.into()),
        }
    }

    async fn remove_from_keyring(
        &self,
        remove: impl FnOnce() -> Result<(), KeyringError> + Send + 'static,
    ) -> Result<(), String> {
        match gio::spawn_blocking(remove).await.unwrap_or(Err(KeyringError::NotUnlocked)) {
            Err(KeyringError::NotUnlocked) => Err(KEYRING_LOCKED.into()),
            Err(KeyringError::NoKeyring) if self.has_keyring() => Err(KEYRING_NOT_RUNNING.into()),
            Err(KeyringError::NoKeyring) | Ok(()) => Ok(()),
        }
    }

    /// Whether the user has a keyring. If the config says that something is in one, there is one, even if it
    /// isn't running now, for example because KeePassXC hasn't been started.
    fn has_keyring(&self) -> bool {
        let uses_keyring = |settings: &Object| settings.values().any(|value| value == "keyring");
        LocationKind::ALL.into_iter().any(|kind| self.is_in_keyring(kind))
            || self.active_pills().iter().any(|pill| uses_keyring(&pill.entry_settings))
    }

    fn is_in_keyring(&self, kind: LocationKind) -> bool {
        self.with_locations(|places| places.setting(kind) == LocationSetting::InKeyring)
    }

    /// Writes in the config where a place is. None removes the setting.
    fn write_location_setting(
        self: &Rc<Self>,
        kind: LocationKind,
        value: Option<Json>,
    ) -> Result<(), String> {
        self.change_config(|text| edit::set_value(text, kind.setting_name(), value.as_ref()))?;
        // The place can change even when the config still says the same.
        self.after_settings_read(|this| this.send_location());
        Ok(())
    }

    /// Calls `action` after the changes that were just written have been read.
    fn after_settings_read(self: &Rc<Self>, action: impl FnOnce(&Rc<Self>) + 'static) {
        let this = Rc::downgrade(self);
        glib::idle_add_local_once(move || {
            if let Some(this) = this.upgrade() {
                action(&this);
            }
        });
    }

    async fn forget_user_data(self: &Rc<Self>) -> CommandResult {
        let mut result = Ok(String::new());
        for kind in LocationKind::ALL {
            match self.remove_location(kind).await.and_then(|()| self.write_location_setting(kind, None)) {
                Ok(()) => {
                    self.known_locations.borrow_mut().remove(&kind);
                }
                // Go on with the rest even so.
                Err(problem) => result = Err(problem),
            }
        }
        for entry in self.active_pills() {
            let mut secrets = self.secret_settings(&entry.pill);
            secrets.retain(|key| entry.entry_settings.contains_key(key));
            for setting in secrets {
                let task = KeyringTask::SaveSecret {
                    pill: entry.pill.clone(),
                    instance: entry.instance.clone(),
                    setting,
                    value: ElementValue::Secret { secret: String::new() },
                };
                if let Err(problem) = Box::pin(self.run_task(task)).await {
                    result = Err(problem);
                }
            }
        }
        self.broker.borrow_mut().last_receivers.clear();
        self.save_last_receivers();
        // The pills learn first that the place has changed, so that they don't ask about the old one again.
        self.after_settings_read(|this| {
            for pill in this.wanted_pills.borrow().keys() {
                this.hub.borrow().send(pill, ToPill::ForgetUser);
            }
        });
        result
    }
}

/// Whether the setting is a secret that is saved in the keyring.
fn is_in_keyring(settings: &Object, setting: &str) -> bool {
    settings.get(setting).and_then(Json::as_str) == Some("keyring")
}

/// Returns the name under which a pill's secrets are in the keyring. The name can't change: users have
/// secrets saved under it.
fn keyring_service(pill: &str) -> String {
    format!("ostrobar-{pill}")
}

fn save_outcome(result: &CommandResult) -> SaveOutcome {
    match result.as_deref().map_err(String::as_str) {
        Ok(SAVED_IN_CONFIG) => SaveOutcome::Config,
        Ok(_) => SaveOutcome::Keyring,
        Err(KEYRING_LOCKED) => SaveOutcome::Locked,
        Err(KEYRING_NOT_RUNNING) => SaveOutcome::KeyringNotRunning,
        Err(reason) => {
            log::warn!("it can't be kept: {reason}");
            SaveOutcome::Failed
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_save_result_has_its_outcome() {
        let results = [
            Ok(SAVED_IN_KEYRING),
            Ok(SAVED_IN_CONFIG),
            Err(KEYRING_LOCKED),
            Err(KEYRING_NOT_RUNNING),
            Err("it's read-only"),
        ];
        let outcomes = results.map(|result| save_outcome(&result.map(Into::into).map_err(Into::into)));
        assert_eq!(
            outcomes,
            [
                SaveOutcome::Keyring,
                SaveOutcome::Config,
                SaveOutcome::Locked,
                SaveOutcome::KeyringNotRunning,
                SaveOutcome::Failed
            ]
        );
    }

    #[test]
    fn a_location_command_needs_valid_coordinates() {
        let location = Location { name: "Here".into(), lat: 1.5, lon: -2.0, home: false };
        assert_eq!(
            KeyringTask::from_words(&["set", "Here", "1.5", "-2"]),
            Some(KeyringTask::SetLocation(LocationKind::Bar, location.clone()))
        );
        assert_eq!(
            KeyringTask::from_words(&["setHome", "Here", "1.5", "-2"]),
            Some(KeyringTask::SetLocation(LocationKind::Home, location))
        );
        for wrong_words in
            [["set", "Here", "91", "0"], ["set", "Here", "1", "NaN"], ["set", "1", "2", "north"]]
        {
            assert_eq!(KeyringTask::from_words(&wrong_words), None, "{wrong_words:?}");
        }
        assert_eq!(
            (KeyringTask::from_words(&["set", "Here"]), KeyringTask::from_words(&["setAtHome", "yes"])),
            (None, None)
        );
    }

    #[test]
    fn a_manager_cant_set_coordinates() {
        assert_eq!(
            KeyringTask::from_manager("location", &json!({ "atHome": true })),
            Some(KeyringTask::SetAtHome(true))
        );
        assert_eq!(
            KeyringTask::from_manager("location", &json!("intoKeyring")),
            Some(KeyringTask::MoveIntoKeyring)
        );
        for wrong_data in [json!("get"), json!({ "name": "Here", "lat": 1, "lon": 2 }), json!(null)] {
            assert_eq!(KeyringTask::from_manager("location", &wrong_data), None);
        }
    }
}
