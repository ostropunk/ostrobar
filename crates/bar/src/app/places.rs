//! What's kept in the keyring: where the bar is and where the user lives (read, told to the pills that need it, and changed),
//! and the pills' own secret settings.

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
/// How soon after the user did something in its card a pill may move the bar.
const JUST: Duration = Duration::from_secs(5);
/// How long a keyring that says something has to finish, before it's looked at.
const SETTLED: Duration = Duration::from_millis(300);
const AWAY: &str = "the keyring your places are in isn't running: nothing's changed";

/// What can be done with them.
#[derive(Debug, Clone, PartialEq)]
pub enum Task {
    Say(Which),
    Set(Which, Location),
    ClearHome,
    /// Whether the bar's place is the user's home.
    AtHome(bool),
    /// Those that are written in the config.
    IntoKeyring,
    /// The places, and whatever else the bar and its pills keep about the user.
    Forget,
    /// A pill's own setting, as a secret.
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
    /// `ostrobar location …`.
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

    /// What a pill that manages the bar may do with them: nothing that says where they are.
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
        // (one that says hello again may be another run of it, that hasn't been told)
        if self.told.borrow_mut().insert(pill.into(), None).is_none() {
            log::info!("{pill}: is told where the bar is");
        }
        self.locate();
    }

    /// Tells those that need it where the bar is, once that's known and each time it's another. What's in the
    /// keyring is read when the first of them comes, and once.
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

    /// What a pill gives another says no more of where home is than the bar does.
    pub(super) fn hide_home(&self, message: &mut ToPill) {
        let kept = self.kept.borrow();
        let find = |which| kept.get(&which).cloned().flatten().flatten();
        let setup = self.setup.borrow();
        Places::new(setup.config.data()).hide_in(&setup.language.t("home", &[]), message, find);
    }

    /// The user may be asked to unlock the keyring, in a window of its own: a pinned card has the keyboard and the
    /// pointer everywhere, and they couldn't answer.
    async fn keyring_waits(&self) {
        // (one that's open asks nothing, and the card keeps the keyboard)
        let asks = gio::spawn_blocking(|| !keyring::is_open()).await.unwrap_or(true);
        self.waiting.set(self.waiting.get() + 1);
        if asks {
            self.windows.borrow().values().for_each(|bar| bar.let_go(true));
        }
    }

    fn keyring_is_done(&self) {
        self.waiting.set(self.waiting.get().saturating_sub(1));
        if self.waiting.get() == 0 {
            self.windows.borrow().values().filter(|bar| bar.rail.away()).for_each(|bar| bar.let_go(false));
        }
    }

    /// One that starts after the bar (KeePassXC at login) is asked for what couldn't be read without it.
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
        // (keyrings differ in which signal says that they're unlocked, so each is a reason to look)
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
            // (dropped, it would hear nothing more: for as long as the bar runs)
            std::mem::forget(heard);
            // (what the bar before this one couldn't read)
            if let Some(this) = looks.upgrade() {
                this.keyring_changed();
            }
        });
    }

    /// The user may have unlocked it after the bar gave up waiting: what couldn't be read is read now, and nobody's
    /// asked anything. Once for each time it's unlocked: what isn't in it won't be there the next moment either.
    fn keyring_changed(self: &Rc<Self>) {
        let missing = self.kept.borrow().values().any(|kept| *kept == Some(None));
        if !missing || self.looks_at_keyring.replace(true) {
            return;
        }
        let this = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            // (it says several things at once, and may not be done with all of them)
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

    /// Something's being read from it, or changed in it.
    pub(super) fn asks_the_keyring(&self) -> bool {
        !self.tasks.borrow().is_empty() || self.kept.borrow().values().any(Option::is_none)
    }

    /// For the bar that takes this one's place, so that the user isn't asked to unlock the keyring again. One that
    /// couldn't be read is said too: it's asked for when a card needs it ([`Self::look_again`]), not at the start.
    pub(super) fn known_places(&self) -> String {
        let kept = self.kept.borrow();
        let known = kept.iter().filter_map(|(which, kept)| Some((which.key().into(), json!(kept.as_ref()?))));
        Json::Object(known.collect()).to_string()
    }

    /// Those that the last bar knew.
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
            // (it may wait for the user to unlock the keyring)
            if let Some(this) = this.upgrade() {
                this.keyring_waits().await;
            }
            let times = this.upgrade().map(|this| this.keyring.get().0);
            let kept = gio::spawn_blocking(move || which.kept()).await.unwrap_or(Ok(None));
            let Some(this) = this.upgrade() else { return };
            // (one that's open and fails all the same isn't read over and over)
            this.was_open.set(this.was_open.get() || kept.is_ok());
            let locked = kept.is_err();
            let found = kept.ok().flatten();
            this.keyring_is_done();
            if found.is_none() {
                log::warn!("the place isn't in the keyring, or the keyring wasn't unlocked");
            }
            // (it started while it was being read)
            let again = found.is_none() && Some(this.keyring.get().0) != times;
            let mut kept = this.kept.borrow_mut();
            // (unless it's been set meanwhile)
            if kept.get(&which) == Some(&None) {
                if again {
                    kept.remove(&which)
                } else {
                    kept.insert(which, Some(found))
                };
            }
            drop(kept);
            this.locate();
            // (it may have been unlocked just as the bar gave up)
            if locked {
                this.keyring_changed();
            }
        });
    }

    /// A card that couldn't be told where the bar is was opened: the user may unlock the keyring now.
    pub(super) fn look_again(self: &Rc<Self>, pill: &str) {
        if self.told.borrow().get(pill).is_some_and(|told| *told == Some(None)) {
            self.read_again();
        }
    }

    // ── changing them ──

    /// A pill in whose card the user chose another place. Each thing done there is good for one move: so one that's gone
    /// wrong can't move the bar by itself, or again and again.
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

    /// Does it, and tells the pill the result.
    pub(super) fn keep(self: &Rc<Self>, pill: &str, request: u64, task: Task) {
        let (this, whose) = (Rc::downgrade(self), pill.to_owned());
        let tell = move |given: Given| {
            let Some(this) = this.upgrade() else { return };
            // (the new location first)
            this.locate();
            this.hub.borrow().tell(&whose, ToPill::Kept { request, outcome: outcome(&given) });
        };
        self.place(task, Box::new(tell));
    }

    /// Secrets whose setting has been taken out of the config go from the keyring too.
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

    /// One after the other: two at once, and the one that ended last was kept, not the one asked for last.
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
                // (the next goes by what this one wrote, and so does whoever asked)
                while this.reading.get() {
                    glib::timeout_future(Duration::from_millis(5)).await;
                }
                // (it stays first until it's done: so the next waits)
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
                // (one place kept, not two)
                self.take_out(Which::Bar).await?;
                self.write(Which::Bar, Some(json!("home")))?;
                Ok(String::new())
            }
            // its own again: where it is now, to be moved later
            Task::AtHome(false) => match self.find(Which::Home).await? {
                Some(home) => self.put(Which::Bar, home).await,
                None => self.write(Which::Bar, None).map(|()| String::new()),
            },
            Task::ClearHome => {
                // the bar stays where it was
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
                    // (the user's own: not the one the bar comes with)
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
                // (before anything's kept)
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

    /// Into the keyring, or the config when there's none.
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

    /// False: there's no keyring. An error when the user keeps it locked: what was to be a secret isn't written out
    /// instead.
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

    /// The config says that something's in it, so there is one, running or not (KeePassXC that isn't started).
    fn has_keyring(&self) -> bool {
        let marked = |own: &Object| own.values().any(|value| value == "keyring");
        Which::ALL.into_iter().any(|which| self.is_in_keyring(which))
            || self.on_bar().iter().any(|pill| marked(&pill.own))
    }

    fn is_in_keyring(&self, which: Which) -> bool {
        self.places(|places| places.find(which) == Says::InKeyring)
    }

    /// What the config says of one.
    fn write(self: &Rc<Self>, which: Which, value: Option<Json>) -> Result<(), String> {
        self.change_config(|text| edit::value(text, which.key(), value.as_ref()))?;
        // (the config may say the same as it did, and the place be another)
        self.once_read(|this| this.locate());
        Ok(())
    }

    /// Once what's been written is read.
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
                // (the rest goes all the same)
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
        // (a pill that's told of another place first doesn't ask about the old one again)
        self.once_read(|this| {
            for pill in this.wanted.borrow().keys() {
                this.hub.borrow().tell(pill, ToPill::Forget);
            }
        });
        given
    }
}

/// Where a pill's secrets are in the keyring: as the QML bar has them.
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
