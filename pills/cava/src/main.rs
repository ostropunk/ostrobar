//! Shows the sound as moving bars while something is playing on this computer.

mod cava_process;

use cava_process::{CavaConfig, RunningCava};
use ostrobar_bus::players::Players;
use ostrobar_pill::{
    Bar, Program, Settings, Start, Waker, elements::view, load_texts, now, number_setting, run, text_setting,
};
use ostrobar_protocol::{
    look::{CardWidth, Color},
    message::{FromPill, Place, ToPill},
    node::{BarsDirection, Kind, Node},
    view::Part,
};
use std::{collections::BTreeMap, io, path::PathBuf, process::ExitCode};

/// How long to wait before `cava` is started again if it has ended by itself, in milliseconds.
const RESTART_DELAY_MS: i64 = 5_000;
/// Players whose names begin with this are on another device, and KDE Connect only shows them here. Their
/// sound isn't heard on this computer.
const REMOTE_PLAYER_PREFIX: &str = "kdeconnect.";

struct Cava {
    /// The pill's name for screen readers.
    name: String,
    /// The user has asked for less motion, so the moving bars aren't shown.
    reduces_motion: bool,
    config: Option<CavaConfig>,
    directions: BTreeMap<String, BarsDirection>,
    config_file: PathBuf,
    players: Players,
    waker: Waker,
    is_playing: bool,
    is_visible: bool,
    cava: Option<RunningCava>,
    /// `cava` failed and isn't started again before this time.
    restart_at: Option<i64>,
    /// What each entry shows now.
    shown_bars: BTreeMap<String, ShownBars>,
}

struct ShownBars {
    /// The pill's name when they were shown. It is part of the view, not of the bars.
    pill_name: String,
    direction: BarsDirection,
    heights: Vec<f32>,
}

fn main() -> ExitCode {
    run::<Cava>()
}

impl Program for Cava {
    fn start(
        bar: &Bar,
        Start { instances, surroundings, state_folder: folder, waker }: Start,
    ) -> io::Result<Self> {
        bar.send_hello(&[], Vec::new())?;
        Ok(Self {
            name: load_texts(&surroundings).t("audio_bars", &[]),
            reduces_motion: surroundings.reduce_motion,
            config: read_config(&instances),
            directions: read_directions(&instances),
            config_file: folder.join("cava.conf"),
            players: Players::start({
                let waker = waker.clone();
                move || waker.wake()
            }),
            waker,
            is_playing: false,
            is_visible: false,
            cava: None,
            restart_at: None,
            shown_bars: BTreeMap::new(),
        })
    }

    fn handle_message(&mut self, _: &Bar, message: ToPill) -> io::Result<()> {
        match message {
            ToPill::Settings { instances } => {
                self.directions = read_directions(&instances);
                self.shown_bars.retain(|name, _| instances.contains_key(name));
                let config = read_config(&instances);
                if config != self.config {
                    (self.config, self.cava) = (config, None);
                }
            }
            ToPill::Surroundings { surroundings } => {
                self.name = load_texts(&surroundings).t("audio_bars", &[]);
                self.reduces_motion = surroundings.reduce_motion;
            }
            ToPill::Visible { visible, .. } => self.is_visible = visible,
            _ => {}
        }
        Ok(())
    }

    fn update(&mut self, bar: &Bar) -> io::Result<()> {
        if let Some(players) = self.players.take_latest() {
            self.is_playing =
                players.iter().any(|player| player.is_playing && is_on_this_computer(&player.name));
        }
        self.start_or_stop_cava();
        self.send_views(bar)
    }

    fn next_wake(&self) -> Option<i64> {
        self.restart_at
    }
}

/// Returns the direction in which each entry's bars grow.
fn read_directions(instances: &BTreeMap<String, Settings>) -> BTreeMap<String, BarsDirection> {
    let read_direction = |settings| match text_setting(settings, "direction") {
        "down" => BarsDirection::Down,
        "center" => BarsDirection::Center,
        _ => BarsDirection::Up,
    };
    instances.iter().map(|(name, settings)| (name.clone(), read_direction(settings))).collect()
}

/// Returns how `cava` should run. There is only one `cava` for all the entries, so the first entry's settings
/// decide.
fn read_config(instances: &BTreeMap<String, Settings>) -> Option<CavaConfig> {
    instances.values().next().map(|settings| CavaConfig {
        bars: number_setting(settings, "bars", 2..=64) as usize,
        framerate: number_setting(settings, "framerate", 10..=60),
    })
}

fn is_on_this_computer(player: &str) -> bool {
    !player.starts_with(REMOTE_PLAYER_PREFIX)
}

impl Cava {
    fn wants_bars(&self) -> bool {
        self.is_playing && !self.reduces_motion
    }

    /// Runs `cava` while its bars can be seen, and stops it otherwise.
    fn start_or_stop_cava(&mut self) {
        let Some(config) = self.config.filter(|_| self.wants_bars() && self.is_visible) else {
            (self.cava, self.restart_at) = (None, None);
            return;
        };
        if self.cava.as_ref().is_some_and(|cava| cava.latest_heights().is_none()) {
            eprintln!("cava has ended");
            (self.cava, self.restart_at) = (None, Some(now() + RESTART_DELAY_MS));
        }
        if self.cava.is_none() && self.restart_at.is_none_or(|restart_at| restart_at <= now()) {
            self.restart_at = None;
            match RunningCava::start(config, &self.config_file, self.waker.clone()) {
                Ok(cava) => self.cava = Some(cava),
                Err(e) => {
                    eprintln!("cava: {e}");
                    self.restart_at = Some(now() + RESTART_DELAY_MS);
                }
            }
        }
    }

    fn send_views(&mut self, bar: &Bar) -> io::Result<()> {
        if !self.wants_bars() {
            for (instance, _) in std::mem::take(&mut self.shown_bars) {
                bar.send(&FromPill::Hide { place: Place::for_instance(instance) })?;
            }
            return Ok(());
        }
        let Some(CavaConfig { bars: bar_count, .. }) = self.config else { return Ok(()) };
        let mut heights = self.cava.as_ref().and_then(RunningCava::latest_heights).unwrap_or_default();
        heights.resize(bar_count, 0.0);
        for (instance, direction) in &self.directions {
            let last_shown = self.shown_bars.get(instance).filter(|bars| bars.pill_name == self.name);
            if last_shown.is_some_and(|bars| bars.direction == *direction && bars.heights == heights) {
                continue;
            }
            let colors = ["accent", "highlight", "warning"].map(Color::theme).to_vec();
            let root = Node::from(Kind::Bars { values: heights.clone(), direction: *direction, colors })
                .id("bars")
                .spoken("");
            let (place, part) = (Place::for_instance(instance.clone()), Part::Tab);
            bar.send(&if last_shown.is_some() {
                FromPill::Update { place, part, nodes: vec![root] }
            } else {
                FromPill::Show { place, part, view: view(root, self.name.clone(), CardWidth::S) }
            })?;
            let shown_bars =
                ShownBars { pill_name: self.name.clone(), direction: *direction, heights: heights.clone() };
            self.shown_bars.insert(instance.clone(), shown_bars);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ostrobar_protocol::message::Surroundings;
    use serde_json::json;
    use std::{env, process::Command};

    /// Set in the process where the pill runs, which has no session bus, so that the user's players aren't heard.
    const WITHOUT_PLAYERS_VARIABLE: &str = "OSTROBAR_CAVA_WITHOUT_PLAYERS";

    #[test]
    fn bars_disappear_if_the_music_stops_when_the_language_changes() {
        if env::var_os(WITHOUT_PLAYERS_VARIABLE).is_none() {
            let mut command = Command::new(env::current_exe().expect("the tests"));
            command.args(["--exact", "tests::bars_disappear_if_the_music_stops_when_the_language_changes"]);
            command
                .env("DBUS_SESSION_BUS_ADDRESS", "unix:path=/nonexistent")
                .env(WITHOUT_PLAYERS_VARIABLE, "1");
            let output = command.output().expect("it runs");
            let printed_text = String::from_utf8_lossy(&output.stdout);
            assert!(printed_text.contains("1 passed"), "{printed_text}");
            return;
        }
        let mut bar = Bar::stand_in();
        let start = Start::for_test(&mut bar, "bars", json!({})).expect("a start");
        let mut cava = Cava::start(&bar, start).expect("a pill");
        // `cava` itself isn't started, since the bars aren't visible.
        cava.is_playing = true;
        cava.update(&bar).expect("shown");
        bar.take_sent();
        let change_language = |cava: &mut Cava, language: &str| {
            let surroundings = Surroundings { language: language.into(), ..Surroundings::default() };
            cava.handle_message(&bar, ToPill::Surroundings { surroundings }).expect("handled");
        };
        change_language(&mut cava, "sv");
        cava.update(&bar).expect("shown");
        assert!(matches!(bar.take_sent().as_slice(), [FromPill::Show { .. }]), "with the new name");
        change_language(&mut cava, "en");
        cava.is_playing = false;
        cava.update(&bar).expect("hidden");
        assert!(matches!(bar.take_sent().as_slice(), [FromPill::Hide { .. }]));
    }

    #[test]
    fn a_phones_player_is_not_heard_here() {
        assert!(is_on_this_computer("mpd") && is_on_this_computer("firefox.instance_1_4570"));
        assert!(!is_on_this_computer("kdeconnect.mpris_5a160ba4"));
    }
}
