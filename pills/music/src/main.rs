//! The playing track, from any player: a tab in a colour of its own, a card that grows out of it, and all of the player.

mod covers;
mod mpd;
mod view;

use covers::Covers;
use mpd::{Ask, Mpd, Now};
use ostrobar_bus::players::{self, Player, Players};
use ostrobar_pill::{Bar, Next, Settings, Words, file, number, words};
use ostrobar_protocol::{
    message::{FromPill, Place, PointerButton, Surroundings, ToPill, Value},
    view::{Part, View},
};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, HashMap},
    io,
    path::PathBuf,
};
use view::{Music, Tab};

const COMMANDS: [&str; 7] = ["toggle", "peek", "playPause", "setPlaying", "playState", "next", "previous"];

/// What's kept.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Kept {
    show_queue: bool,
}

impl Default for Kept {
    fn default() -> Self {
        Self { show_queue: true }
    }
}

struct Pill {
    surroundings: Surroundings,
    words: Words,
    /// How far the arrows go in a track, by entry.
    entries: BTreeMap<String, f64>,
    players: Vec<Player>,
    mpd: Option<Now>,
    asks: Mpd,
    covers: Covers,
    tab: Tab,
    kept: Kept,
    file: PathBuf,
    open: Vec<(Place, Part)>,
    sent: HashMap<(String, Part), View>,
}

fn main() -> io::Result<()> {
    let mut bar = Bar::connect();
    let waker = bar.waker()?;
    let players = Players::start({
        let waker = waker.clone();
        move || waker.wake()
    });
    let surroundings = Surroundings::default();
    let mut pill = Pill {
        words: words(&surroundings),
        surroundings,
        entries: BTreeMap::new(),
        players: Vec::new(),
        mpd: None,
        asks: Mpd::start(waker.clone()),
        covers: Covers::new(waker),
        tab: Tab::default(),
        kept: Kept::default(),
        file: PathBuf::new(),
        open: Vec::new(),
        sent: HashMap::new(),
    };
    loop {
        match bar.next_by(None)? {
            Next::End => return Ok(()),
            Next::Time => {
                let (now, mpd, cover) = (players.take(), pill.asks.take(), pill.covers.take());
                if now.is_none() && mpd.is_none() && !cover {
                    continue;
                }
                pill.players = now.unwrap_or(pill.players);
                pill.mpd = mpd.unwrap_or(pill.mpd);
                pill.show(&bar)?;
            }
            Next::Message(message) => pill.hear(&bar, *message)?,
        }
    }
}

fn is_mpd(player: &Player) -> bool {
    format!("{} {}", player.identity, player.name).to_lowercase().contains("mpd")
}

/// The one that plays, else MPD, else the first.
fn chosen(players: &[Player]) -> Option<&Player> {
    let playing = players.iter().find(|player| player.playing);
    playing.or_else(|| players.iter().find(|player| is_mpd(player))).or(players.first())
}

impl Pill {
    fn hear(&mut self, bar: &Bar, message: ToPill) -> io::Result<()> {
        match message {
            ToPill::Hello { instances, surroundings, state_dir, .. } => {
                bar.hello(&COMMANDS, Vec::new())?;
                self.file = PathBuf::from(state_dir).join("music.json");
                self.kept = file::read(&self.file);
                self.words = words(&surroundings);
                self.surroundings = surroundings;
                self.set(&instances);
            }
            ToPill::Settings { instances } => self.set(&instances),
            ToPill::Surroundings { surroundings } if surroundings != self.surroundings => {
                self.words = words(&surroundings);
                self.surroundings = surroundings;
            }
            ToPill::Opened { place, part, .. } => {
                self.open.retain(|(one, _)| *one != place);
                self.open.push((place, part));
                return Ok(());
            }
            ToPill::Closed { place, .. } => {
                self.open.retain(|(one, _)| *one != place);
                return Ok(());
            }
            ToPill::Click { button: PointerButton::Middle, .. } => return self.act("playPause", None, bar),
            ToPill::Key { action, .. } => {
                return self.act(action.strip_prefix("music.").unwrap_or_default(), None, bar);
            }
            ToPill::Action { action, value, .. } => return self.act(&action, value, bar),
            ToPill::Call { request, command, args } => return self.call(bar, request, &command, &args),
            _ => return Ok(()),
        }
        self.show(bar)
    }

    fn set(&mut self, instances: &BTreeMap<String, Settings>) {
        let step = |settings: &Settings| number(settings, "step", 1..=60) as f64;
        self.entries = instances.iter().map(|(name, settings)| (name.clone(), step(settings))).collect();
        self.sent.retain(|(name, _), _| instances.contains_key(name));
        self.open.retain(|(place, _)| instances.contains_key(&place.instance));
    }

    /// MPD, when that's the player.
    fn mpd(&self) -> Option<&Now> {
        self.mpd.as_ref().filter(|_| chosen(&self.players).is_some_and(is_mpd))
    }

    fn ask(&self, what: players::Ask) {
        if let Some(player) = chosen(&self.players) {
            players::ask(player, what);
        }
    }

    fn act(&mut self, action: &str, value: Option<Value>, bar: &Bar) -> io::Result<()> {
        let modes = self.mpd().map(|mpd| (mpd.status.shuffle, mpd.status.repeat, mpd.status.single));
        match (action, value) {
            ("playPause", _) => {
                let playing = chosen(&self.players).is_some_and(|player| player.playing);
                self.play(!playing);
            }
            ("next", _) => self.ask(players::Ask::Next),
            ("previous", _) => self.ask(players::Ask::Previous),
            ("seek", Some(Value::Number(to))) if modes.is_some() => self.asks.ask(vec![Ask::GoTo(to)]),
            ("seek", Some(Value::Number(to))) => {
                if chosen(&self.players).is_some_and(|player| player.can_seek) {
                    self.ask(players::Ask::GoTo(to));
                }
            }
            ("shuffle", _) => {
                let on = modes.is_some_and(|(shuffle, ..)| shuffle);
                self.asks.ask(vec![Ask::Shuffle(!on)]);
            }
            // off, all of it, one track, off again
            ("repeat", _) => self.asks.ask(match modes {
                Some((_, false, _)) => vec![Ask::Repeat(true)],
                Some((_, true, false)) => vec![Ask::Single(true)],
                Some((_, true, true)) => vec![Ask::Repeat(false), Ask::Single(false)],
                None => Vec::new(),
            }),
            ("queue", _) => {
                self.kept.show_queue = !self.kept.show_queue;
                file::keep(&self.file, &self.kept);
            }
            ("tracks", Some(Value::Text(at))) => {
                self.asks.ask(at.parse().map(Ask::Play).into_iter().collect());
            }
            ("lists", Some(Value::Text(name))) => {
                self.asks.ask(vec![Ask::Playlist(name)]);
                self.tab = Tab::Queue;
            }
            ("tab:queue", _) => self.tab = Tab::Queue,
            ("tab:playlists", _) => self.tab = Tab::Playlists,
            _ => return Ok(()),
        }
        // (a chip that's pressed changes in the bar by itself: it's shown as it is)
        self.sent.retain(|(_, part), _| *part != Part::Full);
        self.show(bar)
    }

    fn play(&self, on: bool) {
        self.ask(if on { players::Ask::Play } else { players::Ask::Pause });
    }

    fn call(&mut self, bar: &Bar, request: u64, command: &str, args: &[String]) -> io::Result<()> {
        let playing = chosen(&self.players).map(|player| player.playing);
        let said = |playing: Option<bool>| match playing {
            Some(true) => "playing",
            Some(false) => "paused",
            None => "no player",
        };
        // (what was asked: the player says so itself a moment later)
        let put = |on: bool| {
            if playing.is_some_and(|playing| playing != on) {
                self.play(on);
            }
            playing.map(|_| on)
        };
        let answer = match (command, args) {
            ("playState", _) => said(playing),
            ("playPause", _) => said(put(playing != Some(true))),
            ("setPlaying", [on]) if on == "true" || on == "false" => said(put(on == "true")),
            ("setPlaying", _) => return bar.reply(request, false, "true or false"),
            ("next", _) => {
                self.ask(players::Ask::Next);
                ""
            }
            ("previous", _) => {
                self.ask(players::Ask::Previous);
                ""
            }
            ("toggle", _) => {
                self.toggle(bar, Part::Full)?;
                ""
            }
            ("peek", _) => {
                self.toggle(bar, Part::Peek)?;
                ""
            }
            _ => return bar.reply(request, false, format!("no command \"{command}\"")),
        };
        bar.reply(request, true, answer)
    }

    fn toggle(&self, bar: &Bar, part: Part) -> io::Result<()> {
        let open = self.open.iter().find(|(_, open)| *open == part || part == Part::Peek);
        match (open, self.entries.keys().next()) {
            (Some((place, _)), _) => bar.send(&FromPill::Close { place: place.clone() }),
            (None, Some(instance)) => bar.send(&FromPill::Open { place: Place::of(instance.clone()), part }),
            (None, None) => Ok(()),
        }
    }

    fn show(&mut self, bar: &Bar) -> io::Result<()> {
        let address = chosen(&self.players).map(|player| player.art.clone()).unwrap_or_default();
        let cover = self.covers.get(&address);
        for (instance, step) in &self.entries {
            let music = Music {
                words: &self.words,
                player: chosen(&self.players),
                mpd: self.mpd(),
                cover: &cover,
                beside: self.kept.show_queue,
                tab: self.tab,
                step: *step,
            };
            let views = [(Part::Tab, music.tab()), (Part::Peek, music.peek()), (Part::Full, music.full())];
            for (part, view) in views {
                let key = (instance.clone(), part);
                if self.sent.get(&key) != Some(&view) {
                    let place = Place::of(instance.clone());
                    bar.send(&FromPill::Show { place, part, view: view.clone() })?;
                    self.sent.insert(key, view);
                }
            }
        }
        Ok(())
    }
}
