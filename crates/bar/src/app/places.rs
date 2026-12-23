//! What is kept in the keyring: where the bar is, where the user lives, and the pills' own secret settings.
//! The bar's place is read, told to the pills that need it, and changed here.

use super::{Answer, App, Given, edit};
use gtk::{gio, glib};
use gtk4 as gtk;
use ostrobar_core::{
    Object,
    about::{self, OnBar},
    keyring::{self, Unkept},
    location::{self, Places, Says, Which},
};
use ostrobar_protocol::message::{Kept, Location, ToPill, Value};
use serde_json::{Value as Json, json};
use std::{rc::Rc, time::Duration};

const LOCKED: &str = "the keyring wasn't unlocked: nothing's changed";
const IN_KEYRING: &str = "kept in the keyring";
const IN_CONFIG: &str = "kept in config.json as text: there's no keyring";
/// How soon after the user did something in a pill's card that pill may move the bar.
const JUST: Duration = Duration::from_secs(5);
/// How long to wait after a signal from the keyring before looking at it, so that it has finished what it is
/// doing.
const SETTLED: Duration = Duration::from_millis(300);
const AWAY: &str = "the keyring your places are in isn't running: nothing's changed";

/// What can be done with the places and the secrets.
#[derive(Debug, Clone, PartialEq)]
pub enum Task {
    Say(Which),
    Set(Which, Location),
    ClearHome,
    /// Whether the bar's place is the user's home.
    AtHome(bool),
    /// Moves the places that are written in the config into the keyring.
    IntoKeyring,
    /// Forgets the places, and whatever else the bar and its pills keep about the user.
    Forget,
    /// Saves one of a pill's own settings as a secret. An empty secret removes it.
    Keep {
        pill: String,
        instance: String,
        setting: String,
        value: Value,
    },
    Drop {
        pill: String,
        setting: String,
    },
}

impl Task {
    /// Reads the words after `ostrobar location`.
    pub fn of(words: &[&str]) -> Option<Self> {
        let place =
            |name: &str, lat: &str, lon: &str| location::place(name, lat.parse().ok()?, lon.parse().ok()?);
        match *words {
            ["get"] => Some(Self::Say(Which::Bar)),
            ["home"] => Some(Self::Say(Which::Home)),
            ["set", name, lat, lon] => Some(Self::Set(Which::Bar, place(name, lat, lon)?)),
            ["setHome", name, lat, lon] => Some(Self::Set(Which::Home, place(name, lat, lon)?)),
            ["clearHome"] => Some(Self::ClearHome),
            ["atHome", on] => Some(Self::AtHome(on.parse().ok()?)),
            _ => None,
        }
    }

    /// Returns the task that a pill that manages the bar asks for. Such a pill can never ask for one that
    /// says where the places are.
    pub fn managed(command: &str, data: &Json) -> Option<Self> {
        match command {
            "place" if data == "intoKeyring" => Some(Self::IntoKeyring),
            "place" => Some(Self::AtHome(data.get("atHome")?.as_bool()?)),
            "forget" => Some(Self::Forget),
            _ => None,
        }
    }
}

impl App {
    pub(super) fn needs(self: &Rc<Self>, pill: &str, needs: &[String]) {
        for other in needs.iter().filter(|n| *n != "location") {
            log::warn!("{pill}: needs \"{other}\", which this bar doesn't have");
        }
        if !needs.iter().any(|n| n == "location") {
            self.told.borrow_mut().remove(pill);
            return;
        }
        // A pill that says hello again may have restarted, so it hasn't been told yet.
        if self.told.borrow_mut().insert(pill.into(), None).is_none() {
            log::info!("{pill}: is told where the bar is");
        }
        self.locate();
    }

    /// Tells the pills that need it where the bar is, as soon as that is known and each time it changes. What
    /// is in the keyring is read only once, when the first such pill comes.
    pub(super) fn locate(self: &Rc<Self>) {
        let automated = self.automations_need_place();
        if self.told.borrow().is_empty() && !automated {
            return;
        }
        let setup = self.setup.borrow();
        let places = Places::new(setup.config.data());
        let wanted = places.in_keyring();
        let mut kept = self.kept.borrow_mut();
        kept.retain(|which, _| wanted.contains(which));
        for which in wanted {
            kept.entry(which).or_insert_with(|| {
                self.read_kept(which);
                None
            });
        }
        if kept.values().any(Option::is_none) {
            return;
        }
        let place = places
            .told(&setup.language.t("home", &[]), |which| kept.get(&which).cloned().flatten().flatten());
        for (pill, told) in self.told.borrow_mut().iter_mut() {
            if told.as_ref() != Some(&place) {
                self.hub.borrow().tell(pill, ToPill::Location { location: place.clone() });
                *told = Some(place.clone());
            }
        }
        drop((setup, kept));
        if automated {
            self.automations_are_at(place);
        }
    }

    /// Hides the user's home in what one pill sends another, so that it says no more about it than the bar
    /// itself does.
    pub(super) fn hide_home(&self, message: &mut ToPill) {
        let kept = self.kept.borrow();
        let find = |which| kept.get(&which).cloned().flatten().flatten();
        let setup = self.setup.borrow();
        Places::new(setup.config.data()).hide_in(&setup.language.t("home", &[]), message, find);
    }

    /// Counts one more wait for the keyring, and makes room for its window. The user may be asked to unlock
    /// the keyring there, but a pinned card has the keyboard and the pointer on every screen, so they
    /// couldn't answer.
    async fn keyring_waits(&self) {
        // A keyring that is already unlocked asks nothing, so the card can keep the keyboard.
        let asks = gio::spawn_blocking(|| !keyring::is_open()).await.unwrap_or(true);
        self.waiting.set(self.waiting.get() + 1);
        if asks {
            self.windows.borrow().values().for_each(|bar| bar.let_go(true));
        }
    }

    fn keyring_is_done(&self) {
        self.waiting.set(self.waiting.get().saturating_sub(1));
        if self.waiting.get() == 0 {
            self.windows
                .borrow()
                .values()
                .filter(|window| window.bar.away())
                .for_each(|window| window.let_go(false));
        }
    }

    /// Reads the places again when a keyring starts after the bar, as KeePassXC does at login, or when one is
    /// unlocked.
    pub(super) fn follow_the_keyring(self: &Rc<Self>) {
        let (came, went) = (Rc::downgrade(self), Rc::downgrade(self));
        let _ = gio::bus_watch_name(
            gio::BusType::Session,
            "org.freedesktop.secrets",
            gio::BusNameWatcherFlags::NONE,
            move |_, _, _| {
                let Some(this) = came.upgrade() else { return };
                let (times, there) = this.keyring.get();
                if !there {
                    this.keyring.set((times + 1, true));
                    this.read_again();
                }
            },
            move |_, _| {
                if let Some(this) = went.upgrade() {
                    this.keyring.set((this.keyring.get().0, false));
                    this.was_open.set(false);
                }
            },
        );
        // Keyrings differ in which signal they send when they are unlocked, so the bar looks after every
        // signal.
        let (this, looks) = (Rc::downgrade(self), Rc::downgrade(self));
        glib::spawn_future_local(async move {
            let Ok(bus) = gio::bus_get_future(gio::BusType::Session).await else { return };
            let heard = bus.subscribe_to_signal(
                Some("org.freedesktop.secrets"),
                None,
                None,
                None,
                None,
                gio::DBusSignalFlags::NONE,
                move |_| {
                    if let Some(this) = this.upgrade() {
                        this.keyring_changed();
                    }
                },
            );
            // If this were dropped, the signals would stop. They are needed for as long as the bar runs.
            std::mem::forget(heard);
            // There may be places that the bar before this one couldn't read.
            if let Some(this) = looks.upgrade() {
                this.keyring_changed();
            }
        });
    }

    /// Reads the places that couldn't be read earlier, because the user may have unlocked the keyring after
    /// the bar stopped waiting. The user isn't asked anything.
    ///
    /// This happens once each time the keyring is unlocked: a place that isn't in it won't be there a moment
    /// later either.
    fn keyring_changed(self: &Rc<Self>) {
        let missing = self.kept.borrow().values().any(|kept| *kept == Some(None));
        if !missing || self.looks_at_keyring.replace(true) {
            return;
        }
        let this = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            // The keyring sends several signals at once, and may not be done with everything yet.
            glib::timeout_future(SETTLED).await;
            if let Some(this) = this.upgrade() {
                this.looks_at_keyring.set(false);
            }
            let open = gio::spawn_blocking(keyring::is_open).await.unwrap_or(false);
            let Some(this) = this.upgrade() else { return };
            if !this.was_open.replace(open) && open {
                this.read_again();
            }
        });
    }

    /// Whether something is being read from the keyring or changed in it.
    pub(super) fn asks_the_keyring(&self) -> bool {
        !self.tasks.borrow().is_empty() || self.kept.borrow().values().any(Option::is_none)
    }

    /// Returns the known places as JSON for the bar that replaces this one, so that the user isn't asked to
    /// unlock the keyring again.
    ///
    /// A place that couldn't be read is included as null. The new bar then asks for it when a card needs it,
    /// see [`Self::look_again`], and not at the start.
    pub(super) fn known_places(&self) -> String {
        let kept = self.kept.borrow();
        let known = kept.iter().filter_map(|(which, kept)| Some((which.key().into(), json!(kept.as_ref()?))));
        Json::Object(known.collect()).to_string()
    }

    /// Takes over the places that the last bar knew.
    pub(super) fn take_over(&self, known: &str) {
        let Ok(known) = serde_json::from_str::<Object>(known) else { return };
        let known = Which::ALL.into_iter().filter_map(|which| {
            let kept = serde_json::from_value(known.get(which.key())?.clone()).ok()?;
            Some((which, Some(kept)))
        });
        self.kept.borrow_mut().extend(known);
    }

    fn read_again(self: &Rc<Self>) {
        self.kept.borrow_mut().retain(|_, kept| *kept != Some(None));
        self.locate();
    }

    fn read_kept(self: &Rc<Self>, which: Which) {
        let this = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            // This may take a while, because the user may have to unlock the keyring.
            if let Some(this) = this.upgrade() {
                this.keyring_waits().await;
            }
            let times = this.upgrade().map(|this| this.keyring.get().0);
            let kept = gio::spawn_blocking(move || which.kept()).await.unwrap_or(Ok(None));
            let Some(this) = this.upgrade() else { return };
            // If the keyring is unlocked and the place still can't be read, this keeps the bar from reading
            // it over and over.
            this.was_open.set(this.was_open.get() || kept.is_ok());
            let locked = kept.is_err();
            let found = kept.ok().flatten();
            this.keyring_is_done();
            if found.is_none() {
                log::warn!("the place isn't in the keyring, or the keyring wasn't unlocked");
            }
            // If a keyring started while the place was being read, it is worth another try.
            let again = found.is_none() && Some(this.keyring.get().0) != times;
            let mut kept = this.kept.borrow_mut();
            // Keep the place if it was set in the meantime.
            if kept.get(&which) == Some(&None) {
                if again {
                    kept.remove(&which)
                } else {
                    kept.insert(which, Some(found))
                };
            }
            drop(kept);
            this.locate();
            // The keyring may have been unlocked just as the bar stopped waiting.
            if locked {
                this.keyring_changed();
            }
        });
    }

    /// Tries the keyring again when the user opens the card of a pill that couldn't be told where the bar is.
    /// The user may unlock it now.
    pub(super) fn look_again(self: &Rc<Self>, pill: &str) {
        if self.told.borrow().get(pill).is_some_and(|told| *told == Some(None)) {
            self.read_again();
        }
    }

    // ── changing them ──

    /// Moves the bar to a place that the user chose in a pill's card. Each thing the user does there allows a
    /// single move, so a faulty pill can't move the bar by itself or again and again.
    pub(super) fn moves(self: &Rc<Self>, pill: &str, request: u64, to: &Location) {
        let just = self.pressed.borrow_mut().remove(pill).is_some_and(|at| at.elapsed() < JUST);
        let place = location::place(&to.name, to.lat, to.lon);
        match place.filter(|_| just && self.told.borrow().contains_key(pill)) {
            Some(place) => self.keep(pill, request, Task::Set(Which::Bar, place)),
            None => {
                log::warn!("{pill}: may not move the bar: only to a place, right after its card was used");
                self.hub.borrow().tell(pill, ToPill::Kept { request, outcome: Kept::Refused });
            }
        }
    }

    /// Carries out a task for a pill, and tells it the result.
    pub(super) fn keep(self: &Rc<Self>, pill: &str, request: u64, task: Task) {
        let (this, whose) = (Rc::downgrade(self), pill.to_owned());
        let tell = move |given: Given| {
            let Some(this) = this.upgrade() else { return };
            // The pill gets the new place before the result.
            this.locate();
            this.hub.borrow().tell(&whose, ToPill::Kept { request, outcome: outcome(&given) });
        };
        self.place(task, Box::new(tell));
    }

    /// Removes the pill's secrets from the keyring when their settings are taken out of the config. A secret
    /// that another entry of the pill still uses stays.
    pub(super) fn drop_secrets(self: &Rc<Self>, its: &OnBar, change: &Object) {
        let secret = |own: &Object, key: &str| own.get(key).and_then(Json::as_str) == Some("keyring");
        for (key, _) in change.iter().filter(|(key, value)| value.is_null() && secret(&its.own, key)) {
            let on_bar = self.on_bar();
            let mut others = on_bar.iter().filter(|o| o.pill == its.pill && o.instance != its.instance);
            if !others.any(|other| secret(&other.own, key)) {
                let task = Task::Drop { pill: its.pill.clone(), setting: key.clone() };
                self.place(task, Box::new(|given| _ = given.inspect_err(|why| log::warn!("{why}"))));
            }
        }
    }

    /// Carries out the tasks one after the other. If two ran at the same time, the one that finished last
    /// would win, not the one that was asked for last.
    pub(super) fn place(self: &Rc<Self>, task: Task, answer: Answer) {
        self.tasks.borrow_mut().push_back((task, answer));
        if self.tasks.borrow().len() > 1 {
            return;
        }
        let this = self.clone();
        glib::spawn_future_local(async move {
            loop {
                let Some(task) = this.tasks.borrow().front().map(|(task, _)| task.clone()) else { return };
                this.keyring_waits().await;
                let given = this.carry_out(task).await;
                this.keyring_is_done();
                // The next task needs the config that this one wrote, and so does whoever asked.
                while this.reading.get() {
                    glib::timeout_future(Duration::from_millis(5)).await;
                }
                // The task stays first in the queue until it is done, so that the next one waits.
                let done = this.tasks.borrow_mut().pop_front();
                if let Some((_, answer)) = done {
                    answer(given);
                }
            }
        });
    }

    async fn carry_out(self: &Rc<Self>, task: Task) -> Given {
        let at_home = self.places(|places| places.bar() == Which::Home);
        match task {
            Task::Say(which) => {
                let which = if which == Which::Bar { self.places(|places| places.bar()) } else { which };
                let place = self.find(which).await?;
                Ok(place.map(|p| format!("{} {} {}", p.name, p.lat, p.lon)).unwrap_or_default())
            }
            Task::Set(which, place) => self.put(which, place).await,
            Task::AtHome(on) if on == at_home => Ok(String::new()),
            Task::AtHome(true) => {
                if self.places(|places| places.find(Which::Home) == Says::Nothing) {
                    return Err("there's no home yet (ostrobar location setHome)".into());
                }
                // The place is then kept only once, as the user's home.
                self.take_out(Which::Bar).await?;
                self.write(Which::Bar, Some(json!("home")))?;
                Ok(String::new())
            }
            // The bar gets a place of its own again. It starts as the home's place, and can be changed later.
            Task::AtHome(false) => match self.find(Which::Home).await? {
                Some(home) => self.put(Which::Bar, home).await,
                None => self.write(Which::Bar, None).map(|()| String::new()),
            },
            Task::ClearHome => {
                // The bar stays where it was.
                if at_home && let Some(home) = self.find(Which::Home).await? {
                    self.put(Which::Bar, home).await?;
                }
                self.take_out(Which::Home).await?;
                self.write(Which::Home, None)?;
                Ok(String::new())
            }
            Task::IntoKeyring => {
                let mut said = String::new();
                for which in Which::ALL {
                    // Only what the user wrote is moved, not the default config's place.
                    let written = Places::new(self.setup.borrow().config.own()).find(which);
                    if let Says::Place(place) = written {
                        said = self.put(which, place).await?;
                    }
                }
                Ok(said)
            }
            Task::Forget => self.forget_all().await,
            Task::Keep { pill, instance, setting, value } => {
                let Value::Secret { secret } = value else { return Err("it isn't a secret".into()) };
                // Check this before anything is kept.
                let known = self.on_bar().iter().any(|p| p.pill == pill && p.instance == instance);
                if !known || !self.secrets(&pill).contains(&setting) {
                    return Err(format!("{pill} has no secret \"{setting}\""));
                }
                let (service, account) = (service(&pill), setting.clone());
                let (value, said) = if secret.is_empty() {
                    self.remove(move || keyring::clear(&service, &account, keyring::UNLOCKED_WITHIN)).await?;
                    (Json::Null, "")
                } else {
                    let (text, label) = (json!(secret), format!("ostrobar: {pill}, {setting}"));
                    let wait = keyring::UNLOCKED_WITHIN;
                    match self
                        .store(move || keyring::store(&service, &account, &label, &secret, wait))
                        .await?
                    {
                        true => (json!("keyring"), IN_KEYRING),
                        false => (text, IN_CONFIG),
                    }
                };
                self.keep_setting(&pill, &instance, &setting, value)?;
                Ok(said.into())
            }
            Task::Drop { pill, setting } => {
                let service = service(&pill);
                self.remove(move || keyring::clear(&service, &setting, keyring::UNLOCKED_WITHIN)).await?;
                Ok(String::new())
            }
        }
    }

    fn secrets(&self, pill: &str) -> Vec<String> {
        about::secrets(&self.setup.borrow().folders, pill)
    }

    fn places<T>(&self, ask: impl FnOnce(Places) -> T) -> T {
        ask(Places::new(self.setup.borrow().config.data()))
    }

    async fn find(&self, which: Which) -> Result<Option<Location>, String> {
        match self.places(|places| places.find(which)) {
            Says::Place(place) => return Ok(Some(place)),
            Says::Nothing => return Ok(None),
            Says::InKeyring => {}
        }
        let known = self.kept.borrow().get(&which).cloned().flatten().flatten();
        if known.is_some() {
            return Ok(known);
        }
        let found = gio::spawn_blocking(move || which.kept().ok().flatten()).await.ok().flatten();
        found.map(Some).ok_or_else(|| "it isn't in the keyring, or the keyring wasn't unlocked".into())
    }

    /// Saves a place in the keyring, or in the config if there is no keyring.
    async fn put(self: &Rc<Self>, which: Which, place: Location) -> Given {
        let secret = place.clone();
        if self.store(move || which.keep(&secret)).await? {
            self.kept.borrow_mut().insert(which, Some(Some(place)));
            self.write(which, Some(json!("keyring")))?;
            Ok(IN_KEYRING.into())
        } else {
            self.write(which, Some(location::written(&place)))?;
            Ok(IN_CONFIG.into())
        }
    }

    async fn take_out(&self, which: Which) -> Result<(), String> {
        self.remove(move || which.forget()).await
    }

    /// Runs `how`, which saves something in the keyring. Returns false if there is no keyring.
    ///
    /// If the user keeps the keyring locked, it returns an error, because something that should be a secret
    /// must not be written to the config instead.
    async fn store(&self, how: impl FnOnce() -> Result<(), Unkept> + Send + 'static) -> Result<bool, String> {
        match gio::spawn_blocking(how).await.unwrap_or(Err(Unkept::Closed)) {
            Ok(()) => Ok(true),
            Err(Unkept::None) if self.has_keyring() => Err(AWAY.into()),
            Err(Unkept::None) => Ok(false),
            Err(Unkept::Closed) => Err(LOCKED.into()),
        }
    }

    async fn remove(&self, how: impl FnOnce() -> Result<(), Unkept> + Send + 'static) -> Result<(), String> {
        match gio::spawn_blocking(how).await.unwrap_or(Err(Unkept::Closed)) {
            Err(Unkept::Closed) => Err(LOCKED.into()),
            Err(Unkept::None) if self.has_keyring() => Err(AWAY.into()),
            Err(Unkept::None) | Ok(()) => Ok(()),
        }
    }

    /// Whether the user has a keyring. If the config says that something is in one, there is one, even if it
    /// isn't running now, for example because KeePassXC hasn't been started.
    fn has_keyring(&self) -> bool {
        let marked = |own: &Object| own.values().any(|value| value == "keyring");
        Which::ALL.into_iter().any(|which| self.is_in_keyring(which))
            || self.on_bar().iter().any(|pill| marked(&pill.own))
    }

    fn is_in_keyring(&self, which: Which) -> bool {
        self.places(|places| places.find(which) == Says::InKeyring)
    }

    /// Writes in the config where a place is. None removes the setting.
    fn write(self: &Rc<Self>, which: Which, value: Option<Json>) -> Result<(), String> {
        self.change_config(|text| edit::value(text, which.key(), value.as_ref()))?;
        // The place can change even when the config still says the same.
        self.once_read(|this| this.locate());
        Ok(())
    }

    /// Calls `then` after the changes that were just written have been read.
    fn once_read(self: &Rc<Self>, then: impl FnOnce(&Rc<Self>) + 'static) {
        let this = Rc::downgrade(self);
        glib::idle_add_local_once(move || {
            if let Some(this) = this.upgrade() {
                then(&this);
            }
        });
    }

    async fn forget_all(self: &Rc<Self>) -> Given {
        let mut given = Ok(String::new());
        for which in Which::ALL {
            match self.take_out(which).await.and_then(|()| self.write(which, None)) {
                Ok(()) => {
                    self.kept.borrow_mut().remove(&which);
                }
                // Go on with the rest even so.
                Err(why) => given = Err(why),
            }
        }
        for its in self.on_bar() {
            let mut secrets = self.secrets(&its.pill);
            secrets.retain(|key| its.own.contains_key(key));
            for setting in secrets {
                let task = Task::Keep {
                    pill: its.pill.clone(),
                    instance: its.instance.clone(),
                    setting,
                    value: Value::Secret { secret: String::new() },
                };
                if let Err(why) = Box::pin(self.carry_out(task)).await {
                    given = Err(why);
                }
            }
        }
        self.share.borrow_mut().last.clear();
        self.share_kept();
        // The pills learn first that the place has changed, so that they don't ask about the old one again.
        self.once_read(|this| {
            for pill in this.wanted.borrow().keys() {
                this.hub.borrow().tell(pill, ToPill::Forget);
            }
        });
        given
    }
}

/// Returns the name under which a pill's secrets are in the keyring. The name can't change: users have
/// secrets saved under it.
fn service(pill: &str) -> String {
    format!("ostrobar-{pill}")
}

fn outcome(given: &Given) -> Kept {
    match given.as_deref().map_err(String::as_str) {
        Ok(IN_CONFIG) => Kept::Config,
        Ok(_) => Kept::Keyring,
        Err(LOCKED) => Kept::Locked,
        Err(AWAY) => Kept::Away,
        Err(why) => {
            log::warn!("it can't be kept: {why}");
            Kept::Failed
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pill_is_told_what_became_of_a_place() {
        let said = [Ok(IN_KEYRING), Ok(IN_CONFIG), Err(LOCKED), Err(AWAY), Err("it's read-only")];
        let told = said.map(|given| outcome(&given.map(Into::into).map_err(Into::into)));
        assert_eq!(told, [Kept::Keyring, Kept::Config, Kept::Locked, Kept::Away, Kept::Failed]);
    }

    #[test]
    fn a_place_thats_said_is_one_on_earth() {
        let here = Location { name: "Here".into(), lat: 1.5, lon: -2.0, home: false };
        assert_eq!(Task::of(&["set", "Here", "1.5", "-2"]), Some(Task::Set(Which::Bar, here.clone())));
        assert_eq!(Task::of(&["setHome", "Here", "1.5", "-2"]), Some(Task::Set(Which::Home, here)));
        for wrong in [["set", "Here", "91", "0"], ["set", "Here", "1", "NaN"], ["set", "1", "2", "north"]] {
            assert_eq!(Task::of(&wrong), None, "{wrong:?}");
        }
        assert_eq!((Task::of(&["set", "Here"]), Task::of(&["atHome", "yes"])), (None, None));
    }

    #[test]
    fn a_pill_cant_say_where_they_are() {
        assert_eq!(Task::managed("place", &json!({ "atHome": true })), Some(Task::AtHome(true)));
        assert_eq!(Task::managed("place", &json!("intoKeyring")), Some(Task::IntoKeyring));
        for wrong in [json!("get"), json!({ "name": "Here", "lat": 1, "lon": 2 }), json!(null)] {
            assert_eq!(Task::managed("place", &wrong), None);
        }
    }
}
