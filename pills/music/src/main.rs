//! Shows the playing track, from any player. It has a tab with its own colour, a card that grows out of the
//! tab, and a full player.

mod covers;
mod mpd;
mod view;

use covers::Covers;
use mpd::{MpdClient, MpdRequest, MpdState};
use ostrobar_bus::players::{self, Player, Players};
use ostrobar_pill::{Bar, Program, SentViews, Settings, Start, Texts, file, load_texts, number_setting, run};
use ostrobar_protocol::{
    message::{ElementValue, Place, PointerButton, ToPill},
    view::Part,
};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, io, path::PathBuf, process::ExitCode};
use view::{Tab, ViewData};

const COMMANDS: [&str; 7] =
    ["toggle", "togglePeek", "playPause", "setPlaying", "playState", "next", "previous"];

/// What is remembered between runs.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct SavedState {
    show_queue: bool,
}

impl Default for SavedState {
    fn default() -> Self {
        Self { show_queue: true }
    }
}

struct Pill {
    texts: Texts,
    /// How many seconds the arrow keys move in a track, by entry.
    seek_seconds: BTreeMap<String, f64>,
    player_watch: Players,
    players: Vec<Player>,
    mpd_state: Option<MpdState>,
    mpd_client: MpdClient,
    covers: Covers,
    selected_tab: Tab,
    saved_state: SavedState,
    state_file: PathBuf,
    open_places: Vec<(Place, Part)>,
    /// Something has changed since the pill was last shown. This has to be tracked, because the position in a
    /// playing track makes every new view differ from the last.
    has_changed: bool,
    sent_views: SentViews,
}

fn main() -> ExitCode {
    run::<Pill>()
}

impl Program for Pill {
    fn start(
        bar: &Bar,
        Start { instances, surroundings, state_folder: folder, waker }: Start,
    ) -> io::Result<Self> {
        bar.send_hello(&COMMANDS, Vec::new())?;
        let state_file = folder.join("music.json");
        Ok(Self {
            texts: load_texts(&surroundings),
            seek_seconds: read_seek_seconds(&instances),
            player_watch: Players::start({
                let waker = waker.clone();
                move || waker.wake()
            }),
            players: Vec::new(),
            mpd_state: None,
            mpd_client: MpdClient::start(waker.clone()),
            covers: Covers::new(waker),
            selected_tab: Tab::default(),
            saved_state: file::read(&state_file),
            state_file,
            open_places: Vec::new(),
            has_changed: true,
            sent_views: SentViews::default(),
        })
    }

    fn handle_message(&mut self, bar: &Bar, message: ToPill) -> io::Result<()> {
        match message {
            ToPill::Settings { instances } => {
                self.seek_seconds = read_seek_seconds(&instances);
                self.sent_views.retain_instances(&instances);
                self.open_places.retain(|(place, _)| instances.contains_key(&place.instance));
                self.has_changed = true;
            }
            ToPill::Surroundings { surroundings } => {
                self.texts = load_texts(&surroundings);
                self.has_changed = true;
            }
            ToPill::Opened { place, part, .. } => {
                self.open_places.retain(|(open_place, _)| *open_place != place);
                self.open_places.push((place, part));
            }
            ToPill::Closed { place, .. } => self.open_places.retain(|(open_place, _)| *open_place != place),
            ToPill::Click { button: PointerButton::Middle, .. } => self.handle_action("playPause", None),
            ToPill::Key { action, .. } => {
                self.handle_action(action.strip_prefix("music.").unwrap_or_default(), None);
            }
            ToPill::Action { action, value, .. } => self.handle_action(&action, value),
            ToPill::Call { request, command, args } => self.run_command(bar, request, &command, &args)?,
            _ => {}
        }
        Ok(())
    }

    fn update(&mut self, bar: &Bar) -> io::Result<()> {
        if let Some(players) = self.player_watch.take_latest() {
            (self.players, self.has_changed) = (players, true);
        }
        if let Some(mpd_state) = self.mpd_client.take_latest() {
            (self.mpd_state, self.has_changed) = (mpd_state, true);
        }
        self.has_changed |= self.covers.take_downloads();
        if std::mem::take(&mut self.has_changed) { self.send_views(bar) } else { Ok(()) }
    }
}

fn read_seek_seconds(instances: &BTreeMap<String, Settings>) -> BTreeMap<String, f64> {
    let seek_seconds = |settings| number_setting(settings, "seekSeconds", 1..=60) as f64;
    instances.iter().map(|(instance, settings)| (instance.clone(), seek_seconds(settings))).collect()
}

fn is_mpd(player: &Player) -> bool {
    format!("{} {}", player.identity, player.name).to_lowercase().contains("mpd")
}

/// Returns the player to show: the one that is playing, or else MPD, or else the first.
fn shown_player(players: &[Player]) -> Option<&Player> {
    let playing = players.iter().find(|player| player.is_playing);
    playing.or_else(|| players.iter().find(|player| is_mpd(player))).or(players.first())
}

impl Pill {
    /// Returns MPD's state, if MPD is the player that is shown.
    fn shown_mpd_state(&self) -> Option<&MpdState> {
        self.mpd_state.as_ref().filter(|_| shown_player(&self.players).is_some_and(is_mpd))
    }

    fn send_to_player(&self, command: players::PlayerCommand) {
        if let Some(player) = shown_player(&self.players) {
            players::send_command(player, command);
        }
    }

    fn handle_action(&mut self, action: &str, value: Option<ElementValue>) {
        let play_modes =
            self.shown_mpd_state().map(|mpd| (mpd.status.shuffle, mpd.status.repeat, mpd.status.single));
        match (action, value) {
            ("playPause", _) => {
                let is_playing = shown_player(&self.players).is_some_and(|player| player.is_playing);
                self.set_playing(!is_playing);
            }
            ("next", _) => self.send_to_player(players::PlayerCommand::Next),
            ("previous", _) => self.send_to_player(players::PlayerCommand::Previous),
            ("seek", Some(ElementValue::Number(position))) if play_modes.is_some() => {
                self.mpd_client.send(vec![MpdRequest::SeekTo(position)])
            }
            ("seek", Some(ElementValue::Number(position))) => {
                if shown_player(&self.players).is_some_and(|player| player.can_seek) {
                    self.send_to_player(players::PlayerCommand::SeekTo(position));
                }
            }
            ("shuffle", _) => {
                let is_shuffling = play_modes.is_some_and(|(shuffle, ..)| shuffle);
                self.mpd_client.send(vec![MpdRequest::Shuffle(!is_shuffling)]);
            }
            // Each press goes one step further: off, repeat everything, repeat one track, and off again.
            ("repeat", _) => self.mpd_client.send(match play_modes {
                Some((_, false, _)) => vec![MpdRequest::Repeat(true)],
                Some((_, true, false)) => vec![MpdRequest::Single(true)],
                Some((_, true, true)) => vec![MpdRequest::Repeat(false), MpdRequest::Single(false)],
                None => Vec::new(),
            }),
            ("queue", _) => {
                self.saved_state.show_queue = !self.saved_state.show_queue;
                file::save(&self.state_file, &self.saved_state);
            }
            ("tracks", Some(ElementValue::Text(index_text))) => {
                self.mpd_client.send(index_text.parse().map(MpdRequest::Play).into_iter().collect());
            }
            ("lists", Some(ElementValue::Text(name))) => {
                self.mpd_client.send(vec![MpdRequest::PlayPlaylist(name)]);
                self.selected_tab = Tab::Queue;
            }
            ("tab:queue", _) => self.selected_tab = Tab::Queue,
            ("tab:playlists", _) => self.selected_tab = Tab::Playlists,
            _ => {}
        }
        // The bar changes a chip by itself when it is pressed. Send the card again to show the real state.
        self.sent_views.forget_part(Part::Full);
        self.has_changed = true;
    }

    fn set_playing(&self, should_play: bool) {
        self.send_to_player(if should_play {
            players::PlayerCommand::Play
        } else {
            players::PlayerCommand::Pause
        });
    }

    fn run_command(&mut self, bar: &Bar, request: u64, command: &str, args: &[String]) -> io::Result<()> {
        let is_playing = shown_player(&self.players).map(|player| player.is_playing);
        let state_text = |is_playing: Option<bool>| match is_playing {
            Some(true) => "playing",
            Some(false) => "paused",
            None => "no player",
        };
        // Answers with what was asked for, because the player only reports the change a moment later.
        let change_playing = |should_play: bool| {
            if is_playing.is_some_and(|is_playing| is_playing != should_play) {
                self.set_playing(should_play);
            }
            is_playing.map(|_| should_play)
        };
        let answer = match (command, args) {
            ("playState", _) => state_text(is_playing),
            ("playPause", _) => state_text(change_playing(is_playing != Some(true))),
            ("setPlaying", [value]) if value == "true" || value == "false" => {
                state_text(change_playing(value == "true"))
            }
            ("setPlaying", _) => return bar.reply(request, false, "true or false"),
            ("next", _) => {
                self.send_to_player(players::PlayerCommand::Next);
                ""
            }
            ("previous", _) => {
                self.send_to_player(players::PlayerCommand::Previous);
                ""
            }
            ("toggle", _) => {
                self.toggle_card(bar, Part::Full)?;
                ""
            }
            ("togglePeek", _) => {
                self.toggle_card(bar, Part::Peek)?;
                ""
            }
            _ => return bar.reply(request, false, format!("no command \"{command}\"")),
        };
        bar.reply(request, true, answer)
    }

    fn toggle_card(&self, bar: &Bar, part: Part) -> io::Result<()> {
        let open_card =
            self.open_places.iter().find(|(_, open_part)| *open_part == part || part == Part::Peek);
        match (open_card, self.seek_seconds.keys().next()) {
            (Some((place, _)), _) => bar.close_card(place),
            (None, Some(instance)) => bar.open_card(Place::for_instance(instance.clone()), part),
            (None, None) => Ok(()),
        }
    }

    fn send_views(&mut self, bar: &Bar) -> io::Result<()> {
        let cover_address =
            shown_player(&self.players).map(|player| player.cover_url.clone()).unwrap_or_default();
        let cover_path = self.covers.find_or_download(&cover_address);
        for (instance, seek_seconds) in &self.seek_seconds {
            let view_data = ViewData {
                texts: &self.texts,
                player: shown_player(&self.players),
                mpd_state: self.shown_mpd_state(),
                cover_path: &cover_path,
                is_queue_shown: self.saved_state.show_queue,
                selected_tab: self.selected_tab,
                seek_seconds: *seek_seconds,
            };
            let views = [
                (Part::Tab, view_data.tab()),
                (Part::Peek, view_data.peek()),
                (Part::Full, view_data.full_card()),
            ];
            self.sent_views.show(bar, &Place::for_instance(instance.clone()), views)?;
        }
        Ok(())
    }
}
