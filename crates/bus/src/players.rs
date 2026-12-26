//! The media players on the session bus, through MPRIS: what each one plays, and how to control it.

use crate::{MAX_RETRIES, RETRY_PAUSE, json_object};
use gio::{BusType, Cancellable, DBusCallFlags, DBusConnection, DBusSignalFlags, glib};
use glib::{Variant, prelude::*};
use ostrobar_core::keep_running;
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

const MPRIS_NAME: &str = "org.mpris.MediaPlayer2";
const MPRIS_PATH: &str = "/org/mpris/MediaPlayer2";
const PLAYER_INTERFACE: &str = "org.mpris.MediaPlayer2.Player";
const PROPERTIES_INTERFACE: &str = "org.freedesktop.DBus.Properties";
const BUS_SERVICE: &str = "org.freedesktop.DBus";
/// How long a player may take to answer, in ms.
const ANSWER_TIME_LIMIT_MS: i32 = 2_000;
/// The number of microseconds in a second. Players give times in microseconds.
const MICROSECONDS_PER_SECOND: f64 = 1e6;

#[derive(Debug, Clone, PartialEq)]
pub struct Player {
    /// The player's name on the bus, without the beginning that all players share. Examples are "mpd" and
    /// "firefox.instance_1_23".
    pub name: String,
    /// The name that the player has for itself.
    pub identity: String,
    pub is_playing: bool,
    pub title: String,
    pub artist: String,
    pub album: String,
    /// The address of the cover picture.
    pub cover_url: String,
    pub year: String,
    pub track_number: String,
    /// The length in seconds, or 0 if the player doesn't tell.
    pub length: f64,
    pub can_seek: bool,
    track_id: String,
    /// The position in seconds when the player was last asked, and when that was.
    asked_position: f64,
    asked_at: Instant,
}

impl Player {
    /// Returns the current position in seconds.
    pub fn position(&self) -> f64 {
        let elapsed = if self.is_playing { self.asked_at.elapsed().as_secs_f64() } else { 0.0 };
        let position = self.asked_position + elapsed;
        if self.length > 0.0 { position.min(self.length) } else { position }
    }

    fn from_properties(name: &str, identity: &str, properties: &Map<String, Json>) -> Self {
        let empty = Map::new();
        let metadata = properties.get("Metadata").and_then(Json::as_object).unwrap_or(&empty);
        let text = |key: &str| match metadata.get(key) {
            Some(Json::String(value)) => value.clone(),
            Some(Json::Array(values)) => {
                values.iter().filter_map(Json::as_str).collect::<Vec<_>>().join(", ")
            }
            Some(Json::Number(number)) => number.to_string(),
            _ => String::new(),
        };
        let seconds = |value: Option<&Json>| {
            value.and_then(Json::as_f64).unwrap_or(0.0).max(0.0) / MICROSECONDS_PER_SECOND
        };
        Self {
            name: name.into(),
            identity: identity.into(),
            is_playing: properties.get("PlaybackStatus").is_some_and(|status| status == "Playing"),
            title: text("xesam:title"),
            artist: text("xesam:artist"),
            album: text("xesam:album"),
            cover_url: text("mpris:artUrl"),
            year: text("xesam:contentCreated").chars().take(4).collect(),
            track_number: text("xesam:trackNumber"),
            length: seconds(metadata.get("mpris:length")),
            can_seek: properties.get("CanSeek").is_some_and(|value| value == true),
            track_id: text("mpris:trackid"),
            asked_position: seconds(properties.get("Position")),
            asked_at: Instant::now(),
        }
    }
}

/// The media players, followed on a thread of their own. `wake` is called each time something has changed.
#[derive(Debug)]
pub struct Players(Arc<Mutex<Option<Vec<Player>>>>);

impl Players {
    pub fn start(wake: impl Fn() + Send + Sync + 'static) -> Self {
        let latest_players = Arc::new(Mutex::new(None));
        let (shared_players, wake) = (latest_players.clone(), Arc::new(wake));
        keep_running("the players", move |on_started| {
            let (shared_players, wake) = (shared_players.clone(), wake.clone());
            let on_change = move |players: Vec<Player>| {
                *shared_players.lock().unwrap_or_else(PoisonError::into_inner) = Some(players);
                wake();
            };
            let connect = || gio::bus_get_sync(BusType::Session, Cancellable::NONE);
            follow_players(connect, on_change, on_started).map_err(io::Error::other)
        });
        Self(latest_players)
    }

    /// Returns all players in the order that they appeared, or None if nothing has changed since the last
    /// call.
    pub fn take_latest(&self) -> Option<Vec<Player>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).take()
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PlayerCommand {
    Play,
    Pause,
    Next,
    Previous,
    /// Goes to a position, in seconds.
    SeekTo(f64),
}

/// Tells a player to do something. This happens on another thread, so the caller doesn't have to wait.
pub fn send_command(player: &Player, command: PlayerCommand) {
    let (method, parameters) = match command {
        PlayerCommand::Play => ("Play", None),
        PlayerCommand::Pause => ("Pause", None),
        PlayerCommand::Next => ("Next", None),
        PlayerCommand::Previous => ("Previous", None),
        PlayerCommand::SeekTo(position) => {
            let Ok(track) = glib::variant::ObjectPath::try_from(player.track_id.clone()) else { return };
            ("SetPosition", Some((track, (position * MICROSECONDS_PER_SECOND) as i64).to_variant()))
        }
    };
    let service = format!("{MPRIS_NAME}.{}", player.name);
    thread::spawn(move || {
        let result = gio::bus_get_sync(BusType::Session, Cancellable::NONE).and_then(|bus| {
            let (no_cancellable, flags) = (Cancellable::NONE, DBusCallFlags::NO_AUTO_START);
            bus.call_sync(
                Some(&service),
                MPRIS_PATH,
                PLAYER_INTERFACE,
                method,
                parameters.as_ref(),
                None,
                flags,
                ANSWER_TIME_LIMIT_MS,
                no_cancellable,
            )
        });
        if let Err(e) = result {
            report_problem(&service, method, &e);
        }
    });
}

/// Writes to the log that a player couldn't be asked something, unless it has just been closed.
fn report_problem(service: &str, method: &str, error: &glib::Error) {
    if !has_left(error) {
        eprintln!("{service}: {method}: {}", error.message());
    }
}

/// Whether the error only says that a program isn't on the bus any more, or that it left before it answered. One that
/// is there but doesn't answer in time gives another error.
fn has_left(error: &glib::Error) -> bool {
    matches!(
        error.kind(),
        Some(gio::DBusError::NameHasNoOwner | gio::DBusError::ServiceUnknown | gio::DBusError::NoReply)
    )
}

struct KnownPlayer {
    name: String,
    /// The unique address of the player on the bus, which its signals come from.
    owner: String,
    identity: String,
    /// None until the player has answered for the first time.
    player: Option<Player>,
    is_asking: bool,
    /// The player changed while it was being asked, so it has to be asked again.
    must_ask_again: bool,
    /// How many times it has been asked again because it couldn't answer.
    retries: u32,
}

struct Follower {
    bus: DBusConnection,
    players: RefCell<Vec<KnownPlayer>>,
    on_change: Box<dyn Fn(Vec<Player>)>,
}

/// Follows the players until the connection to the bus is lost.
fn follow_players(
    connect: impl FnOnce() -> Result<DBusConnection, glib::Error>,
    on_change: impl Fn(Vec<Player>) + 'static,
    on_started: &mut dyn FnMut(),
) -> Result<(), glib::Error> {
    let context = glib::MainContext::new();
    let follow_until_closed = || {
        let bus = connect()?;
        bus.set_exit_on_close(false);
        let main_loop = glib::MainLoop::new(Some(&context), false);
        let closed_handler = bus.connect_closed({
            let main_loop = main_loop.clone();
            move |_, _, _| main_loop.quit()
        });
        on_started();
        let follower = Rc::new(Follower {
            bus: bus.clone(),
            players: RefCell::default(),
            on_change: Box::new(on_change),
        });
        let handle_name_change = {
            let follower = follower.clone();
            move |signal: gio::DBusSignalRef| {
                let Some((name, _, owner)) = signal.parameters.get::<(String, String, String)>() else {
                    return;
                };
                if let Some(name) = player_name(&name) {
                    follower.update_owner(name, &owner);
                }
            }
        };
        let name_subscription = bus.subscribe_to_signal(
            Some(BUS_SERVICE),
            Some(BUS_SERVICE),
            Some("NameOwnerChanged"),
            None,
            Some(MPRIS_NAME),
            DBusSignalFlags::MATCH_ARG0_NAMESPACE,
            handle_name_change,
        );
        let make_change_handler = || {
            let follower = follower.clone();
            move |signal: gio::DBusSignalRef| {
                let players = follower.players.borrow();
                let names = players.iter().filter(|player| player.owner == signal.sender_name);
                let names: Vec<_> = names.map(|player| player.name.clone()).collect();
                drop(players);
                names.iter().for_each(|name| follower.refresh_player(name));
            }
        };
        let no_flags = DBusSignalFlags::NONE;
        let change_subscription = bus.subscribe_to_signal(
            None,
            Some(PROPERTIES_INTERFACE),
            Some("PropertiesChanged"),
            Some(MPRIS_PATH),
            None,
            no_flags,
            make_change_handler(),
        );
        let seek_subscription = bus.subscribe_to_signal(
            None,
            Some(PLAYER_INTERFACE),
            Some("Seeked"),
            Some(MPRIS_PATH),
            None,
            no_flags,
            make_change_handler(),
        );
        context.spawn_local({
            let follower = follower.clone();
            async move { follower.find_running_players().await }
        });
        main_loop.run();
        drop((name_subscription, change_subscription, seek_subscription));
        bus.disconnect(closed_handler);
        Err(glib::Error::new(gio::IOErrorEnum::Closed, "the session's bus is gone"))
    };
    context
        .with_thread_default(follow_until_closed)
        .unwrap_or_else(|e| Err(glib::Error::new(gio::IOErrorEnum::Failed, &e.to_string())))
}

/// Returns the player's name without the beginning that all players share, or None if it isn't a player.
/// playerctld is left out, because it only passes on what other players say.
fn player_name(name: &str) -> Option<&str> {
    name.strip_prefix(MPRIS_NAME)?.strip_prefix('.').filter(|name| *name != "playerctld")
}

impl Follower {
    async fn call_method(
        &self,
        service: &str,
        path: &str,
        interface: &str,
        method: &str,
        parameters: Option<Variant>,
    ) -> Option<Variant> {
        let flags = DBusCallFlags::NO_AUTO_START;
        let request = self.bus.call_future(
            Some(service),
            path,
            interface,
            method,
            parameters.as_ref(),
            None,
            flags,
            ANSWER_TIME_LIMIT_MS,
        );
        request.await.inspect_err(|e| report_problem(service, method, e)).ok()
    }

    /// Finds the players that were already running.
    async fn find_running_players(self: Rc<Self>) {
        let names =
            self.call_method(BUS_SERVICE, "/org/freedesktop/DBus", BUS_SERVICE, "ListNames", None).await;
        let names = names.and_then(|names| names.get::<(Vec<String>,)>()).unwrap_or_default().0;
        let names: BTreeSet<_> = names.iter().filter_map(|name| player_name(name)).collect();
        for name in &names {
            let parameters = (format!("{MPRIS_NAME}.{name}"),).to_variant();
            let owner = self
                .call_method(
                    BUS_SERVICE,
                    "/org/freedesktop/DBus",
                    BUS_SERVICE,
                    "GetNameOwner",
                    Some(parameters),
                )
                .await;
            if let Some((owner,)) = owner.and_then(|owner| owner.get::<(String,)>()) {
                self.update_owner(name, &owner);
            }
        }
        if names.is_empty() {
            self.report_players();
        }
    }

    /// Updates the list when a player appears. If `owner` is empty, the player has gone.
    fn update_owner(self: &Rc<Self>, name: &str, owner: &str) {
        if self.players.borrow().iter().any(|player| player.name == name && player.owner == owner) {
            return;
        }
        let count_before = self.players.borrow().len();
        self.players.borrow_mut().retain(|player| player.name != name);
        if owner.is_empty() {
            if self.players.borrow().len() < count_before {
                self.report_players();
            }
            return;
        }
        let new_player = KnownPlayer {
            name: name.into(),
            owner: owner.into(),
            identity: String::new(),
            player: None,
            is_asking: false,
            must_ask_again: false,
            retries: 0,
        };
        self.players.borrow_mut().push(new_player);
        self.refresh_player(name);
    }

    /// Asks a player for its whole state. The signal about a change isn't enough, because not all players
    /// include the position in the track.
    fn refresh_player(self: &Rc<Self>, name: &str) {
        let owner = {
            let mut players = self.players.borrow_mut();
            let Some(player) = players.iter_mut().find(|player| player.name == name) else { return };
            if std::mem::replace(&mut player.is_asking, true) {
                player.must_ask_again = true;
                return;
            }
            player.owner.clone()
        };
        let (follower, name) = (self.clone(), name.to_owned());
        glib::MainContext::ref_thread_default().spawn_local(async move {
            // A program can have several names, and each of them is a player of its own here.
            let is_same = |player: &KnownPlayer| player.name == name && player.owner == owner;
            loop {
                let parameters = |interface: &str| Some((interface,).to_variant());
                let answer = follower
                    .call_method(
                        &owner,
                        MPRIS_PATH,
                        PROPERTIES_INTERFACE,
                        "GetAll",
                        parameters(PLAYER_INTERFACE),
                    )
                    .await;
                let is_known =
                    follower.players.borrow().iter().any(|player| is_same(player) && player.player.is_some());
                let identity_answer = match is_known {
                    true => None,
                    false => {
                        follower
                            .call_method(
                                &owner,
                                MPRIS_PATH,
                                PROPERTIES_INTERFACE,
                                "GetAll",
                                parameters(MPRIS_NAME),
                            )
                            .await
                    }
                };
                let to_object = |answer: Option<Variant>| {
                    answer.and_then(|value| json_object(&value.try_child_value(0)?))
                };
                let (must_ask_again, must_retry) = {
                    let mut players = follower.players.borrow_mut();
                    // The player may have gone in the meantime.
                    let Some(player) = players.iter_mut().find(|player| is_same(player)) else { return };
                    if let Some(properties) = to_object(identity_answer) {
                        player.identity =
                            properties.get("Identity").and_then(Json::as_str).unwrap_or_default().into();
                    }
                    if let Some(properties) = to_object(answer) {
                        player.player =
                            Some(Player::from_properties(&player.name, &player.identity, &properties));
                    }
                    player.is_asking = std::mem::take(&mut player.must_ask_again);
                    let must_retry =
                        !player.is_asking && player.player.is_none() && player.retries < MAX_RETRIES;
                    player.retries += u32::from(must_retry);
                    (player.is_asking, must_retry)
                };
                follower.report_players();
                if must_retry {
                    glib::timeout_future(RETRY_PAUSE).await;
                    return follower.refresh_player(&name);
                }
                if !must_ask_again {
                    return;
                }
            }
        });
    }

    /// A program with several names is only passed on under the first one.
    fn report_players(&self) {
        let players = self.players.borrow();
        let mut owners = BTreeSet::new();
        let shown_players =
            players.iter().filter(|player| player.player.is_some() && owners.insert(&player.owner));
        (self.on_change)(shown_players.filter_map(|player| player.player.clone()).collect());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_service::{Service, connect_to, wait_for};
    use ostrobar_fuzz::PrivateBus;
    use serde_json::json;
    use std::time::Duration;

    const PLAYER_XML: &str = r#"<node>
        <interface name="org.mpris.MediaPlayer2"><property name="Identity" type="s" access="read"/></interface>
        <interface name="org.mpris.MediaPlayer2.Player">
            <property name="PlaybackStatus" type="s" access="read"/>
        </interface>
    </node>"#;

    /// Follows the players on the test's own bus, until that bus is closed.
    fn follow_players_on(bus: &PrivateBus) -> Players {
        let latest_players = Arc::new(Mutex::new(None));
        let (shared_players, address) = (latest_players.clone(), bus.address.clone());
        thread::spawn(move || {
            let on_change = move |players| *shared_players.lock().unwrap() = Some(players);
            follow_players(|| connect_to(&address), on_change, &mut || {})
        });
        let players = Players(latest_players);
        assert!(wait_for_players(&players, &[]), "it follows them, and there are none yet");
        players
    }

    /// Waits until the players that are shown have these names.
    fn wait_for_players(players: &Players, names: &[&str]) -> bool {
        wait_for(|| {
            players.take_latest().is_some_and(|players| {
                players.iter().map(|player| player.name.as_str()).collect::<Vec<_>>() == names
            })
        })
    }

    fn start_player(bus: &PrivateBus) -> Service {
        Service::start(&bus.address, PLAYER_XML, |property| match property {
            "Identity" => "Songs".to_variant(),
            _ => "Playing".to_variant(),
        })
    }

    #[test]
    fn a_player_with_two_names_is_shown_once_until_it_has_given_up_both() {
        let bus = PrivateBus::start();
        let players = follow_players_on(&bus);
        let player = start_player(&bus);
        player.add_object(MPRIS_PATH);
        player.take_name("org.mpris.MediaPlayer2.songs");
        player.take_name("org.mpris.MediaPlayer2.songs.window1");
        assert!(wait_for_players(&players, &["songs"]));
        thread::sleep(Duration::from_millis(200));
        assert!(players.take_latest().is_none_or(|players| players.len() == 1));
        player.give_up_name("org.mpris.MediaPlayer2.songs");
        assert!(wait_for_players(&players, &["songs.window1"]));
        player.give_up_name("org.mpris.MediaPlayer2.songs.window1");
        assert!(wait_for_players(&players, &[]));
    }

    #[test]
    fn a_player_that_cant_answer_at_first_is_asked_again() {
        let bus = PrivateBus::start();
        let players = follow_players_on(&bus);
        let player = start_player(&bus);
        player.take_name("org.mpris.MediaPlayer2.songs");
        thread::sleep(Duration::from_millis(200));
        player.add_object(MPRIS_PATH);
        assert!(wait_for_players(&players, &["songs"]));
    }

    fn player_from_json(properties: Json) -> Player {
        Player::from_properties("mpd", "MPD", properties.as_object().unwrap())
    }

    #[test]
    fn metadata_is_read() {
        let player = player_from_json(json!({
            "PlaybackStatus": "Paused", "Position": 61_500_000, "CanSeek": true,
            "Metadata": {
                "xesam:title": "Hello", "xesam:artist": ["A", "B"], "xesam:album": "Songs",
                "xesam:contentCreated": "1999-05-01", "xesam:trackNumber": 7, "mpris:length": 180_000_000
            }
        }));
        let texts = (
            player.title.as_str(),
            player.artist.as_str(),
            player.year.as_str(),
            player.track_number.as_str(),
        );
        assert_eq!(texts, ("Hello", "A, B", "1999", "7"));
        assert_eq!(
            (player.position(), player.length, player.is_playing, player.can_seek),
            (61.5, 180.0, false, true)
        );
    }

    #[test]
    fn position_stops_at_the_end() {
        let length = json!({ "mpris:length": 10_000_000 });
        let mut player = player_from_json(
            json!({ "PlaybackStatus": "Playing", "Position": 9_000_000, "Metadata": length }),
        );
        assert!((9.0..9.5).contains(&player.position()));
        player.asked_position = 11.0;
        assert_eq!(player.position(), 10.0);
    }

    #[test]
    fn a_player_without_properties_is_empty() {
        let player = player_from_json(json!({}));
        assert_eq!((player.title.as_str(), player.length, player.is_playing), ("", 0.0, false));
    }

    #[test]
    fn a_player_that_was_closed_is_no_problem_but_other_errors_are() {
        let bus_error = |name: &str| {
            gio::DBusError::new_for_dbus_error(&format!("org.freedesktop.DBus.Error.{name}"), "made up")
        };
        for name in ["NameHasNoOwner", "ServiceUnknown", "NoReply"] {
            assert!(has_left(&bus_error(name)), "{name}");
        }
        for name in ["UnknownMethod", "AccessDenied", "Failed", "InvalidArgs"] {
            assert!(!has_left(&bus_error(name)), "{name}");
        }
        let too_slow = glib::Error::new(gio::IOErrorEnum::TimedOut, "made up");
        assert!(!has_left(&too_slow));
    }

    #[test]
    fn only_players_have_player_names() {
        assert_eq!(player_name("org.mpris.MediaPlayer2.mpd"), Some("mpd"));
        assert_eq!(player_name("org.mpris.MediaPlayer2.playerctld"), None);
        assert_eq!(player_name("org.mpris.MediaPlayer2x"), None);
    }
}
