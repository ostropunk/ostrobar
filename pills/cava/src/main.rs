//! Shows the sound as moving bars while something is playing on this computer.

mod sound;

use ostrobar_bus::players::Players;
use ostrobar_pill::{
    Bar, Program, Settings, Start, Waker, load_texts, now, number_setting, parts::view, run, text_setting,
};
use ostrobar_protocol::{
    look::{CardWidth, Color},
    message::{FromPill, Place, ToPill},
    node::{Grow, Kind, Node},
    view::Part,
};
use sound::{Manner, Sound};
use std::{collections::BTreeMap, io, path::PathBuf, process::ExitCode};

/// How long to wait before `cava` is started again if it has ended by itself, in milliseconds.
const AGAIN: i64 = 5_000;
/// Players whose names begin with this are on another device, and KDE Connect only shows them here. Their
/// sound isn't heard on this computer.
const ELSEWHERE: &str = "kdeconnect.";

struct Cava {
    /// The pill's name for screen readers.
    name: String,
    /// The user has asked for less motion, so the moving bars aren't shown.
    still: bool,
    manner: Option<Manner>,
    entries: BTreeMap<String, Grow>,
    file: PathBuf,
    players: Players,
    waker: Waker,
    plays: bool,
    seen: bool,
    sound: Option<Sound>,
    /// `cava` failed and isn't started again before this time.
    waits: Option<i64>,
    /// What each entry shows now.
    shown: BTreeMap<String, (Grow, Vec<f32>)>,
}

fn main() -> ExitCode {
    run::<Cava>()
}

impl Program for Cava {
    fn start(bar: &Bar, Start { instances, surroundings, folder, waker }: Start) -> io::Result<Self> {
        bar.hello(&[], Vec::new())?;
        Ok(Self {
            name: load_texts(&surroundings).t("audio_bars", &[]),
            still: surroundings.reduce_motion,
            manner: manner(&instances),
            entries: ways(&instances),
            file: folder.join("cava.conf"),
            players: Players::start({
                let waker = waker.clone();
                move || waker.wake()
            }),
            waker,
            plays: false,
            seen: false,
            sound: None,
            waits: None,
            shown: BTreeMap::new(),
        })
    }

    fn handle_message(&mut self, _: &Bar, message: ToPill) -> io::Result<()> {
        match message {
            ToPill::Settings { instances } => {
                self.entries = ways(&instances);
                self.shown.retain(|name, _| instances.contains_key(name));
                let manner = manner(&instances);
                if manner != self.manner {
                    (self.manner, self.sound) = (manner, None);
                }
            }
            ToPill::Surroundings { surroundings } => {
                self.name = load_texts(&surroundings).t("audio_bars", &[]);
                self.still = surroundings.reduce_motion;
                // If the bars should no longer be shown, the list is still needed to hide them.
                if self.is_shown() {
                    self.shown.clear();
                }
            }
            ToPill::Seen { seen } => self.seen = seen,
            _ => {}
        }
        Ok(())
    }

    fn update(&mut self, bar: &Bar) -> io::Result<()> {
        if let Some(players) = self.players.take() {
            self.plays = players.iter().any(|player| player.playing && is_here(&player.name));
        }
        self.listen();
        self.show(bar)
    }

    fn next_wake(&self) -> Option<i64> {
        self.waits
    }
}

/// Returns the direction in which each entry's bars grow.
fn ways(instances: &BTreeMap<String, Settings>) -> BTreeMap<String, Grow> {
    let way = |settings| match text_setting(settings, "direction") {
        "down" => Grow::Down,
        "center" => Grow::Center,
        _ => Grow::Up,
    };
    instances.iter().map(|(name, settings)| (name.clone(), way(settings))).collect()
}

/// Returns how `cava` should run. There is only one `cava` for all the entries, so the first entry's settings
/// decide.
fn manner(instances: &BTreeMap<String, Settings>) -> Option<Manner> {
    instances.values().next().map(|settings| Manner {
        bars: number_setting(settings, "bars", 2..=64) as usize,
        framerate: number_setting(settings, "framerate", 10..=60),
    })
}

fn is_here(player: &str) -> bool {
    !player.starts_with(ELSEWHERE)
}

impl Cava {
    fn is_shown(&self) -> bool {
        self.plays && !self.still
    }

    /// Runs `cava` while its bars can be seen, and stops it otherwise.
    fn listen(&mut self) {
        let Some(manner) = self.manner.filter(|_| self.is_shown() && self.seen) else {
            (self.sound, self.waits) = (None, None);
            return;
        };
        if self.sound.as_ref().is_some_and(|sound| sound.now().is_none()) {
            eprintln!("cava has ended");
            (self.sound, self.waits) = (None, Some(now() + AGAIN));
        }
        if self.sound.is_none() && self.waits.is_none_or(|waits| waits <= now()) {
            self.waits = None;
            match Sound::start(manner, &self.file, self.waker.clone()) {
                Ok(sound) => self.sound = Some(sound),
                Err(e) => {
                    eprintln!("cava: {e}");
                    self.waits = Some(now() + AGAIN);
                }
            }
        }
    }

    fn show(&mut self, bar: &Bar) -> io::Result<()> {
        if !self.is_shown() {
            for (instance, _) in std::mem::take(&mut self.shown) {
                bar.send(&FromPill::Hide { place: Place::of(instance) })?;
            }
            return Ok(());
        }
        let Some(Manner { bars, .. }) = self.manner else { return Ok(()) };
        let mut values = self.sound.as_ref().and_then(Sound::now).unwrap_or_default();
        values.resize(bars, 0.0);
        for (instance, grow) in &self.entries {
            let before = self.shown.get(instance);
            if before.is_some_and(|before| *before == (*grow, values.clone())) {
                continue;
            }
            let colors = ["accent", "highlight", "warning"].map(Color::theme).to_vec();
            let root = Node::from(Kind::Bars { values: values.clone(), direction: *grow, colors })
                .id("bars")
                .spoken("");
            let (place, part) = (Place::of(instance.clone()), Part::Tab);
            bar.send(&if before.is_some() {
                FromPill::Update { place, part, nodes: vec![root] }
            } else {
                FromPill::Show { place, part, view: view(root, self.name.clone(), CardWidth::S) }
            })?;
            self.shown.insert(instance.clone(), (*grow, values.clone()));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_phones_player_is_not_heard_here() {
        assert!(is_here("mpd") && is_here("firefox.instance_1_4570"));
        assert!(!is_here("kdeconnect.mpris_5a160ba4"));
    }
}
