//! The media players on the session bus, through MPRIS: what each one plays, and how to control it.

use crate::object;
use gio::{BusType, Cancellable, DBusCallFlags, DBusConnection, DBusSignalFlags, glib};
use glib::{Variant, prelude::*};
use ostrobar_core::keep;
use serde_json::{Map, Value as Json};
use std::{
    cell::RefCell,
    collections::BTreeSet,
    io,
    rc::Rc,
    sync::{Arc, Mutex, PoisonError},
    thread,
    time::Instant,
};

const NAME: &str = "org.mpris.MediaPlayer2";
const PATH: &str = "/org/mpris/MediaPlayer2";
const PLAYER: &str = "org.mpris.MediaPlayer2.Player";
const PROPERTIES: &str = "org.freedesktop.DBus.Properties";
const BUS: &str = "org.freedesktop.DBus";
/// How long a player may take to answer, in ms.
const PATIENCE: i32 = 2_000;
/// The number of microseconds in a second. Players give times in microseconds.
const SECOND: f64 = 1e6;

#[derive(Debug, Clone, PartialEq)]
pub struct Player {
    /// The player's name on the bus, without the beginning that all players share. Examples are "mpd" and
    /// "firefox.instance_1_23".
    pub name: String,
    /// The name that the player has for itself.
    pub identity: String,
    pub playing: bool,
    pub title: String,
    pub artist: String,
    pub album: String,
    /// The address of the cover picture.
    pub art: String,
    pub year: String,
    pub number: String,
    /// The length in seconds, or 0 if the player doesn't tell.
    pub length: f64,
    pub can_seek: bool,
    track: String,
    /// The position in seconds when the player was last asked, and when that was.
    was_at: f64,
    asked: Instant,
}

impl Player {
    /// Returns the current position in seconds.
    pub fn position(&self) -> f64 {
        let gone = if self.playing { self.asked.elapsed().as_secs_f64() } else { 0.0 };
        let at = self.was_at + gone;
        if self.length > 0.0 { at.min(self.length) } else { at }
    }

    fn read(name: &str, identity: &str, said: &Map<String, Json>) -> Self {
        let empty = Map::new();
        let track = said.get("Metadata").and_then(Json::as_object).unwrap_or(&empty);
        let word = |key: &str| match track.get(key) {
            Some(Json::String(word)) => word.clone(),
            Some(Json::Array(all)) => all.iter().filter_map(Json::as_str).collect::<Vec<_>>().join(", "),
            Some(Json::Number(number)) => number.to_string(),
            _ => String::new(),
        };
        let seconds = |value: Option<&Json>| value.and_then(Json::as_f64).unwrap_or(0.0).max(0.0) / SECOND;
        Self {
            name: name.into(),
            identity: identity.into(),
            playing: said.get("PlaybackStatus").is_some_and(|status| status == "Playing"),
            title: word("xesam:title"),
            artist: word("xesam:artist"),
            album: word("xesam:album"),
            art: word("mpris:artUrl"),
            year: word("xesam:contentCreated").chars().take(4).collect(),
            number: word("xesam:trackNumber"),
            length: seconds(track.get("mpris:length")),
            can_seek: said.get("CanSeek").is_some_and(|can| can == true),
            track: word("mpris:trackid"),
            was_at: seconds(said.get("Position")),
            asked: Instant::now(),
        }
    }
}

/// The media players, followed on a thread of their own. `wake` is called each time something has changed.
#[derive(Debug)]
pub struct Players(Arc<Mutex<Option<Vec<Player>>>>);

impl Players {
    pub fn start(wake: impl Fn() + Send + Sync + 'static) -> Self {
        let latest = Arc::new(Mutex::new(None));
        let (its, wake) = (latest.clone(), Arc::new(wake));
        keep("the players", move |began| {
            let (its, wake) = (its.clone(), wake.clone());
            let tell = move |now: Vec<Player>| {
                *its.lock().unwrap_or_else(PoisonError::into_inner) = Some(now);
                wake();
            };
            follow(tell, began).map_err(io::Error::other)
        });
        Self(latest)
    }

    /// Returns all players in the order that they appeared, or None if nothing has changed since the last
    /// call.
    pub fn take(&self) -> Option<Vec<Player>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).take()
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Ask {
    Play,
    Pause,
    Next,
    Previous,
    /// Goes to a position, in seconds.
    GoTo(f64),
}

/// Tells a player to do something. This happens on another thread, so the caller doesn't have to wait.
pub fn ask(player: &Player, what: Ask) {
    let (method, about) = match what {
        Ask::Play => ("Play", None),
        Ask::Pause => ("Pause", None),
        Ask::Next => ("Next", None),
        Ask::Previous => ("Previous", None),
        Ask::GoTo(to) => {
            let Ok(track) = glib::variant::ObjectPath::try_from(player.track.clone()) else { return };
            ("SetPosition", Some((track, (to * SECOND) as i64).to_variant()))
        }
    };
    let service = format!("{NAME}.{}", player.name);
    thread::spawn(move || {
        let done = gio::bus_get_sync(BusType::Session, Cancellable::NONE).and_then(|bus| {
            let (none, flags) = (Cancellable::NONE, DBusCallFlags::NO_AUTO_START);
            bus.call_sync(Some(&service), PATH, PLAYER, method, about.as_ref(), None, flags, PATIENCE, none)
        });
        if let Err(e) = done {
            eprintln!("{service}: {method}: {}", e.message());
        }
    });
}

struct Held {
    name: String,
    /// The unique address of the player on the bus, which its signals come from.
    owner: String,
    identity: String,
    /// None until the player has answered for the first time.
    player: Option<Player>,
    asking: bool,
    /// The player changed while it was being asked, so it has to be asked again.
    again: bool,
}

struct Follower {
    bus: DBusConnection,
    held: RefCell<Vec<Held>>,
    tell: Box<dyn Fn(Vec<Player>)>,
}

/// Follows the players until the connection to the bus is lost.
fn follow(tell: impl Fn(Vec<Player>) + 'static, began: &mut dyn FnMut()) -> Result<(), glib::Error> {
    let context = glib::MainContext::new();
    let run = || {
        let bus = gio::bus_get_sync(BusType::Session, Cancellable::NONE)?;
        bus.set_exit_on_close(false);
        let main = glib::MainLoop::new(Some(&context), false);
        let gone = bus.connect_closed({
            let main = main.clone();
            move |_, _, _| main.quit()
        });
        began();
        let all = Rc::new(Follower { bus: bus.clone(), held: RefCell::default(), tell: Box::new(tell) });
        let comes = {
            let all = all.clone();
            move |signal: gio::DBusSignalRef| {
                let Some((name, _, owner)) = signal.parameters.get::<(String, String, String)>() else {
                    return;
                };
                if let Some(name) = its_name(&name) {
                    all.is_at(name, &owner);
                }
            }
        };
        let names = bus.subscribe_to_signal(
            Some(BUS),
            Some(BUS),
            Some("NameOwnerChanged"),
            None,
            Some(NAME),
            DBusSignalFlags::MATCH_ARG0_NAMESPACE,
            comes,
        );
        let hears = || {
            let all = all.clone();
            move |signal: gio::DBusSignalRef| {
                let at = all.held.borrow().iter().position(|held| held.owner == signal.sender_name);
                at.into_iter().for_each(|at| all.look(at));
            }
        };
        let none = DBusSignalFlags::NONE;
        let changes = bus.subscribe_to_signal(
            None,
            Some(PROPERTIES),
            Some("PropertiesChanged"),
            Some(PATH),
            None,
            none,
            hears(),
        );
        let seeks =
            bus.subscribe_to_signal(None, Some(PLAYER), Some("Seeked"), Some(PATH), None, none, hears());
        context.spawn_local({
            let all = all.clone();
            async move { all.begin().await }
        });
        main.run();
        drop((names, changes, seeks));
        bus.disconnect(gone);
        Err(glib::Error::new(gio::IOErrorEnum::Closed, "the session's bus is gone"))
    };
    context
        .with_thread_default(run)
        .unwrap_or_else(|e| Err(glib::Error::new(gio::IOErrorEnum::Failed, &e.to_string())))
}

/// Returns the player's name without the beginning that all players share, or None if it isn't a player.
/// playerctld is left out, because it only passes on what other players say.
fn its_name(name: &str) -> Option<&str> {
    name.strip_prefix(NAME)?.strip_prefix('.').filter(|name| *name != "playerctld")
}

impl Follower {
    async fn call(
        &self,
        to: &str,
        path: &str,
        interface: &str,
        method: &str,
        about: Option<Variant>,
    ) -> Option<Variant> {
        let flags = DBusCallFlags::NO_AUTO_START;
        let call =
            self.bus.call_future(Some(to), path, interface, method, about.as_ref(), None, flags, PATIENCE);
        call.await.inspect_err(|e| eprintln!("{to}: {method}: {}", e.message())).ok()
    }

    /// Finds the players that were already running.
    async fn begin(self: Rc<Self>) {
        let names = self.call(BUS, "/org/freedesktop/DBus", BUS, "ListNames", None).await;
        let names = names.and_then(|names| names.get::<(Vec<String>,)>()).unwrap_or_default().0;
        let names: BTreeSet<_> = names.iter().filter_map(|name| its_name(name)).collect();
        for name in &names {
            let about = (format!("{NAME}.{name}"),).to_variant();
            let owner = self.call(BUS, "/org/freedesktop/DBus", BUS, "GetNameOwner", Some(about)).await;
            if let Some((owner,)) = owner.and_then(|owner| owner.get::<(String,)>()) {
                self.is_at(name, &owner);
            }
        }
        if names.is_empty() {
            self.say();
        }
    }

    /// Updates the list when a player appears. If `owner` is empty, the player has gone.
    fn is_at(self: &Rc<Self>, name: &str, owner: &str) {
        if self.held.borrow().iter().any(|held| held.name == name && held.owner == owner) {
            return;
        }
        let before = self.held.borrow().len();
        self.held.borrow_mut().retain(|held| held.name != name);
        if owner.is_empty() {
            if self.held.borrow().len() < before {
                self.say();
            }
            return;
        }
        let (name, owner) = (name.to_owned(), owner.to_owned());
        let held = Held { name, owner, identity: String::new(), player: None, asking: false, again: false };
        self.held.borrow_mut().push(held);
        // The index is read first, so that the list isn't borrowed while `look` changes it.
        let last = self.held.borrow().len() - 1;
        self.look(last);
    }

    /// Asks a player for its whole state. The signal about a change isn't enough, because not all players
    /// include the position in the track.
    fn look(self: &Rc<Self>, at: usize) {
        let owner = {
            let mut all = self.held.borrow_mut();
            let Some(held) = all.get_mut(at) else { return };
            if std::mem::replace(&mut held.asking, true) {
                held.again = true;
                return;
            }
            held.owner.clone()
        };
        let all = self.clone();
        glib::MainContext::ref_thread_default().spawn_local(async move {
            loop {
                let about = |interface: &str| Some((interface,).to_variant());
                let said = all.call(&owner, PATH, PROPERTIES, "GetAll", about(PLAYER)).await;
                let known = all.held.borrow().iter().any(|held| held.owner == owner && held.player.is_some());
                let itself = match known {
                    true => None,
                    false => all.call(&owner, PATH, PROPERTIES, "GetAll", about(NAME)).await,
                };
                let read = |said: Option<Variant>| said.and_then(|said| object(&said.try_child_value(0)?));
                let mut now = all.held.borrow_mut();
                // The player may have gone in the meantime.
                let Some(held) = now.iter_mut().find(|held| held.owner == owner) else { return };
                if let Some(itself) = read(itself) {
                    held.identity = itself.get("Identity").and_then(Json::as_str).unwrap_or_default().into();
                }
                if let Some(said) = read(said) {
                    held.player = Some(Player::read(&held.name, &held.identity, &said));
                }
                let again = std::mem::take(&mut held.again);
                held.asking = again;
                drop(now);
                all.say();
                if !again {
                    return;
                }
            }
        });
    }

    fn say(&self) {
        (self.tell)(self.held.borrow().iter().filter_map(|held| held.player.clone()).collect());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn read(said: Json) -> Player {
        Player::read("mpd", "MPD", said.as_object().unwrap())
    }

    #[test]
    fn what_it_plays() {
        let player = read(json!({
            "PlaybackStatus": "Paused", "Position": 61_500_000, "CanSeek": true,
            "Metadata": {
                "xesam:title": "Hello", "xesam:artist": ["A", "B"], "xesam:album": "Songs",
                "xesam:contentCreated": "1999-05-01", "xesam:trackNumber": 7, "mpris:length": 180_000_000
            }
        }));
        let said =
            (player.title.as_str(), player.artist.as_str(), player.year.as_str(), player.number.as_str());
        assert_eq!(said, ("Hello", "A, B", "1999", "7"));
        assert_eq!(
            (player.position(), player.length, player.playing, player.can_seek),
            (61.5, 180.0, false, true)
        );
    }

    #[test]
    fn goes_on_but_never_past_its_end() {
        let length = json!({ "mpris:length": 10_000_000 });
        let mut player =
            read(json!({ "PlaybackStatus": "Playing", "Position": 9_000_000, "Metadata": length }));
        assert!((9.0..9.5).contains(&player.position()));
        player.was_at = 11.0;
        assert_eq!(player.position(), 10.0);
    }

    #[test]
    fn one_that_says_nothing() {
        let player = read(json!({}));
        assert_eq!((player.title.as_str(), player.length, player.playing), ("", 0.0, false));
    }

    #[test]
    fn names() {
        assert_eq!(its_name("org.mpris.MediaPlayer2.mpd"), Some("mpd"));
        assert_eq!(its_name("org.mpris.MediaPlayer2.playerctld"), None);
        assert_eq!(its_name("org.mpris.MediaPlayer2x"), None);
    }
}
