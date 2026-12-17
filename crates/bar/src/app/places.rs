//! Where the bar is, and where the user lives: read, told to the pills that need it, and changed.

use super::{Answer, App, Given, edit};
use gtk::{gio, glib};
use gtk4 as gtk;
use ostrobar_core::{
    keyring::Unkept,
    location::{self, Places, Says, Which},
};
use ostrobar_protocol::message::{Location, ToPill};
use serde_json::{Value as Json, json};
use std::{rc::Rc, time::Duration};

const LOCKED: &str = "the keyring wasn't unlocked: nothing's changed";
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
}

impl Task {
    /// `ostrobar-rs location …`.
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
        if self.told.borrow().is_empty() {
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
        let place = places.told(|which| kept.get(&which).cloned().flatten().flatten());
        for (pill, told) in self.told.borrow_mut().iter_mut() {
            if told.as_ref() != Some(&place) {
                self.hub.borrow().tell(pill, ToPill::Location { location: place.clone() });
                *told = Some(place.clone());
            }
        }
    }

    fn read_kept(self: &Rc<Self>, which: Which) {
        let this = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            // (it may wait for the user to unlock the keyring)
            let found = gio::spawn_blocking(move || which.kept()).await.ok().flatten();
            let Some(this) = this.upgrade() else { return };
            if found.is_none() {
                log::warn!("the place isn't in the keyring, or the keyring wasn't unlocked");
            }
            // (unless it's been set meanwhile)
            if let Some(kept @ None) = this.kept.borrow_mut().get_mut(&which) {
                *kept = Some(found);
            }
            this.locate();
        });
    }

    /// A card that couldn't be told where the bar is was opened: the user may unlock the keyring now.
    pub(super) fn look_again(self: &Rc<Self>, pill: &str) {
        if self.told.borrow().get(pill).is_some_and(|told| *told == Some(None)) {
            self.kept.borrow_mut().retain(|_, kept| *kept != Some(None));
            self.locate();
        }
    }

    // ── changing them ──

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
                let given = this.carry_out(task).await;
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
                    return Err("there's no home yet (ostrobar-rs location setHome)".into());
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
        }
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
        let found = gio::spawn_blocking(move || which.kept()).await.ok().flatten();
        found.map(Some).ok_or_else(|| "it isn't in the keyring, or the keyring wasn't unlocked".into())
    }

    /// Into the keyring, or the config when there's none. Into neither when the user keeps the keyring locked: what
    /// was to be a secret isn't written out instead.
    async fn put(self: &Rc<Self>, which: Which, place: Location) -> Given {
        let secret = place.clone();
        let kept = gio::spawn_blocking(move || which.keep(&secret)).await.unwrap_or(Err(Unkept::Closed));
        match kept {
            Ok(()) => {
                self.kept.borrow_mut().insert(which, Some(Some(place)));
                self.write(which, Some(json!("keyring")))?;
                Ok("kept in the keyring".into())
            }
            // (KeePassXC that isn't started: there is one, but not now)
            Err(Unkept::None) if Which::ALL.into_iter().any(|which| self.is_in_keyring(which)) => {
                Err(AWAY.into())
            }
            Err(Unkept::None) => {
                self.write(which, Some(location::written(&place)))?;
                Ok("kept in config.json as text: there's no keyring".into())
            }
            Err(Unkept::Closed) => Err(LOCKED.into()),
        }
    }

    async fn take_out(&self, which: Which) -> Result<(), String> {
        match gio::spawn_blocking(move || which.forget()).await.unwrap_or(Err(Unkept::Closed)) {
            Err(Unkept::Closed) => Err(LOCKED.into()),
            Err(Unkept::None) if self.is_in_keyring(which) => Err(AWAY.into()),
            Err(Unkept::None) | Ok(()) => Ok(()),
        }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_place_thats_said_is_one_on_earth() {
        let here = Location { name: "Here".into(), lat: 1.5, lon: -2.0 };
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
