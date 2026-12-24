//! Shows the playing track, from any player. It has a tab with its own colour, a card that grows out of the
//! tab, and a full player.

mod covers;
mod mpd;
mod view;

use covers::Covers;
use mpd::{Ask, Mpd, Now};
use ostrobar_bus::players::{self, Player, Players};
use ostrobar_pill::{Bar, Program, SentViews, Settings, Start, Words, file, load_texts, number_setting, run};
use ostrobar_protocol::{
    message::{Place, PointerButton, ToPill, Value},
    view::Part,
};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, io, path::PathBuf, process::ExitCode};
use view::{Music, Tab};

const COMMANDS: [&str; 7] = ["toggle", "peek", "playPause", "setPlaying", "playState", "next", "previous"];

/// What is remembered between runs.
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
    words: Words,
    /// How many seconds the arrow keys move in a track, by entry.
    entries: BTreeMap<String, f64>,
    watch: Players,
    players: Vec<Player>,
    mpd: Option<Now>,
    asks: Mpd,
    covers: Covers,
    tab: Tab,
    kept: Kept,
    file: PathBuf,
    open: Vec<(Place, Part)>,
    /// Something has changed since the pill was last shown. This has to be tracked, because the position in a
    /// playing track makes every new view differ from the last.
    changed: bool,
    sent: SentViews,
}

fn main() -> ExitCode {
    run::<Pill>()
}

impl Program for Pill {
    fn start(bar: &Bar, Start { instances, surroundings, folder, waker }: Start) -> io::Result<Self> {
        bar.hello(&COMMANDS, Vec::new())?;
        let file = folder.join("music.json");
        Ok(Self {
            words: load_texts(&surroundings),
            entries: steps(&instances),
            watch: Players::start({
                let waker = waker.clone();
                move || waker.wake()
            }),
            players: Vec::new(),
            mpd: None,
            asks: Mpd::start(waker.clone()),
            covers: Covers::new(waker),
            tab: Tab::default(),
            kept: file::read(&file),
            file,
            open: Vec::new(),
            changed: true,
            sent: SentViews::default(),
        })
    }

    fn handle_message(&mut self, bar: &Bar, message: ToPill) -> io::Result<()> {
        match message {
            ToPill::Settings { instances } => {
                self.entries = steps(&instances);
                self.sent.retain_entries(&instances);
                self.open.retain(|(place, _)| instances.contains_key(&place.instance));
                self.changed = true;
            }
            ToPill::Surroundings { surroundings } => {
                self.words = load_texts(&surroundings);
                self.changed = true;
            }
            ToPill::Opened { place, part, .. } => {
                self.open.retain(|(one, _)| *one != place);
                self.open.push((place, part));
            }
            ToPill::Closed { place, .. } => self.open.retain(|(one, _)| *one != place),
            ToPill::Click { button: PointerButton::Middle, .. } => self.act("playPause", None),
            ToPill::Key { action, .. } => {
                self.act(action.strip_prefix("music.").unwrap_or_default(), None);
            }
            ToPill::Action { action, value, .. } => self.act(&action, value),
            ToPill::Call { request, command, args } => self.call(bar, request, &command, &args)?,
            _ => {}
        }
        Ok(())
    }

    fn update(&mut self, bar: &Bar) -> io::Result<()> {
        if let Some(players) = self.watch.take() {
            (self.players, self.changed) = (players, true);
        }
        if let Some(mpd) = self.asks.take() {
            (self.mpd, self.changed) = (mpd, true);
        }
        self.changed |= self.covers.take();
        if std::mem::take(&mut self.changed) { self.show(bar) } else { Ok(()) }
    }
}

fn steps(instances: &BTreeMap<String, Settings>) -> BTreeMap<String, f64> {
    let step = |settings| number_setting(settings, "step", 1..=60) as f64;
    instances.iter().map(|(name, settings)| (name.clone(), step(settings))).collect()
}

fn is_mpd(player: &Player) -> bool {
    format!("{} {}", player.identity, player.name).to_lowercase().contains("mpd")
}

/// Returns the player to show: the one that is playing, or else MPD, or else the first.
fn chosen(players: &[Player]) -> Option<&Player> {
    let playing = players.iter().find(|player| player.playing);
    playing.or_else(|| players.iter().find(|player| is_mpd(player))).or(players.first())
}

impl Pill {
    /// Returns MPD's state, if MPD is the player that is shown.
    fn mpd(&self) -> Option<&Now> {
        self.mpd.as_ref().filter(|_| chosen(&self.players).is_some_and(is_mpd))
    }

    fn ask(&self, what: players::Ask) {
        if let Some(player) = chosen(&self.players) {
            players::ask(player, what);
        }
    }

    fn act(&mut self, action: &str, value: Option<Value>) {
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
            // Each press goes one step further: off, repeat everything, repeat one track, and off again.
            ("repeat", _) => self.asks.ask(match modes {
                Some((_, false, _)) => vec![Ask::Repeat(true)],
                Some((_, true, false)) => vec![Ask::Single(true)],
                Some((_, true, true)) => vec![Ask::Repeat(false), Ask::Single(false)],
                None => Vec::new(),
            }),
            ("queue", _) => {
                self.kept.show_queue = !self.kept.show_queue;
                file::save(&self.file, &self.kept);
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
            _ => {}
        }
        // The bar changes a chip by itself when it is pressed. Send the card again to show the real state.
        self.sent.forget(Part::Full);
        self.changed = true;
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
        // Answers with what was asked for, because the player only reports the change a moment later.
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
            (Some((place, _)), _) => bar.close(place),
            (None, Some(instance)) => bar.open(Place::of(instance.clone()), part),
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
            self.sent.show(bar, &Place::of(instance.clone()), views)?;
        }
        Ok(())
    }
}
