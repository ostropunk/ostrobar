//! The sound as bars, while something plays on this computer.

mod sound;

use ostrobar_bus::players::Players;
use ostrobar_pill::{Bar, Next, Settings, now, number, words};
use ostrobar_protocol::{
    look::{CardWidth, Color},
    message::{FromPill, Place, Surroundings, ToPill},
    node::{Grow, Kind, Node},
    view::{Part, Style, View},
};
use sound::{Manner, Sound};
use std::{collections::BTreeMap, io, path::PathBuf};

/// How long until `cava` is started again when it has ended by itself, in ms.
const AGAIN: i64 = 5_000;
/// The players of another device, that KDE Connect shows here: their sound isn't.
const ELSEWHERE: &str = "kdeconnect.";

struct Cava {
    surroundings: Surroundings,
    manner: Option<Manner>,
    entries: BTreeMap<String, Grow>,
    file: PathBuf,
    plays: bool,
    seen: bool,
    sound: Option<Sound>,
    /// Not before then.
    waits: Option<i64>,
    /// What's shown, by entry.
    shown: BTreeMap<String, (Grow, Vec<f32>)>,
}

fn main() -> io::Result<()> {
    let mut bar = Bar::connect();
    let waker = bar.waker()?;
    let players = Players::start({
        let waker = waker.clone();
        move || waker.wake()
    });
    let mut pill = Cava {
        surroundings: Surroundings::default(),
        manner: None,
        entries: BTreeMap::new(),
        file: PathBuf::new(),
        plays: false,
        seen: false,
        sound: None,
        waits: None,
        shown: BTreeMap::new(),
    };
    loop {
        let next = bar.next_by(pill.waits)?;
        match next {
            Next::End => return Ok(()),
            Next::Time => {
                if let Some(players) = players.take() {
                    pill.plays = players.iter().any(|player| player.playing && is_here(&player.name));
                }
            }
            Next::Message(message) => match *message {
                ToPill::Hello { instances, surroundings, state_dir, .. } => {
                    bar.hello(&[], Vec::new())?;
                    pill.file = PathBuf::from(state_dir).join("cava.conf");
                    pill.surroundings = surroundings;
                    pill.set(&instances);
                }
                ToPill::Settings { instances } => pill.set(&instances),
                ToPill::Surroundings { surroundings } if surroundings != pill.surroundings => {
                    pill.surroundings = surroundings;
                    // (its name may be in another language; with nothing to show now it's hidden first)
                    if pill.is_shown() {
                        pill.shown.clear();
                    }
                }
                ToPill::Seen { seen } => pill.seen = seen,
                _ => continue,
            },
        }
        pill.listen(&waker);
        pill.show(&bar)?;
    }
}

fn is_here(player: &str) -> bool {
    !player.starts_with(ELSEWHERE)
}

impl Cava {
    fn set(&mut self, instances: &BTreeMap<String, Settings>) {
        let grow = |settings: &Settings| match settings.get("direction").and_then(|way| way.as_str()) {
            Some("down") => Grow::Down,
            Some("center") => Grow::Center,
            _ => Grow::Up,
        };
        self.entries = instances.iter().map(|(name, settings)| (name.clone(), grow(settings))).collect();
        self.shown.retain(|name, _| instances.contains_key(name));
        let manner = instances.values().next().map(|settings| Manner {
            bars: number(settings, "bars", 2..=64) as usize,
            framerate: number(settings, "framerate", 10..=60),
        });
        if manner != self.manner {
            (self.manner, self.sound) = (manner, None);
        }
    }

    /// Moving bars aren't for those who want little motion.
    fn is_shown(&self) -> bool {
        self.plays && !self.surroundings.reduce_motion
    }

    /// `cava` runs while its bars are seen.
    fn listen(&mut self, waker: &ostrobar_pill::Waker) {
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
            match Sound::start(manner, &self.file, waker.clone()) {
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
                let name = words(&self.surroundings).t("audio_bars", &[]);
                let view =
                    View { root, name, width: CardWidth::default(), style: Style::default(), focus: None };
                FromPill::Show { place, part, view }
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
