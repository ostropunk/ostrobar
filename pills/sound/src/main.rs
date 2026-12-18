//! The volume: of the output, the microphone and the apps that play. The wheel on the tab changes it, the middle button
//! mutes it. Where the bar can't be seen, a change shows on the screen.

mod pipewire;
mod view;

use ostrobar_pill::{Bar, Changer, Next, Settings, Waker, Words, now, number, words};
use ostrobar_protocol::{
    message::{FromPill, Place, PointerButton, Surroundings, ToPill, Value},
    view::{Part, View},
};
use pipewire::{Follower, Graph, Level, Node, Said, What, choose};
use std::{
    collections::{BTreeMap, HashMap},
    io,
};

struct Entry {
    osd: bool,
    level: bool,
    /// Both as shares: 5 % is 0.05.
    step: f64,
    most: f64,
}

/// A level as it's told of: the device, its volume in % and whether it's muted.
type Told = Option<(u32, i64, bool)>;

struct Pill {
    surroundings: Surroundings,
    words: Words,
    entries: BTreeMap<String, Entry>,
    graph: Graph,
    changer: Changer<u32>,
    waker: Waker,
    /// Where its card is open: the microphone is listened to only then.
    open: Vec<Place>,
    heard: Option<Level>,
    /// The output's and the microphone's, as last told of.
    told: [Told; 2],
    sent: HashMap<(String, Part), View>,
}

fn main() -> io::Result<()> {
    let mut bar = Bar::connect();
    let waker = bar.waker()?;
    let follower = Follower::start(waker.clone());
    let surroundings = Surroundings::default();
    let mut pill = Pill {
        words: words(&surroundings),
        surroundings,
        entries: BTreeMap::new(),
        graph: Graph::default(),
        changer: Changer::start(),
        waker,
        open: Vec::new(),
        heard: None,
        told: [None; 2],
        sent: HashMap::new(),
    };
    loop {
        match bar.next_by(pill.graph.done_by())? {
            Next::End => return Ok(()),
            Next::Time => {
                let mut changed = pill.graph.done_by().is_some_and(|by| by <= now());
                pill.graph.look(now());
                while let Some(said) = follower.take() {
                    match said {
                        Said::Anew => pill.graph = Graph::default(),
                        Said::Objects(objects) => pill.graph.take(objects),
                    }
                    changed = true;
                }
                if changed {
                    pill.changed(&bar)?;
                } else {
                    pill.show_level(&bar)?;
                }
            }
            Next::Message(message) => match *message {
                ToPill::Hello { instances, surroundings, .. } => {
                    bar.hello(&[], Vec::new())?;
                    pill.words = words(&surroundings);
                    pill.surroundings = surroundings;
                    pill.set(&instances);
                    pill.show(&bar)?;
                }
                ToPill::Settings { instances } => {
                    pill.set(&instances);
                    pill.show(&bar)?;
                }
                ToPill::Surroundings { surroundings } if surroundings != pill.surroundings => {
                    pill.words = words(&surroundings);
                    pill.surroundings = surroundings;
                    pill.show(&bar)?;
                }
                ToPill::Opened { place, .. } => {
                    if !pill.open.contains(&place) {
                        pill.open.push(place);
                    }
                    pill.listen();
                }
                ToPill::Closed { place, .. } => {
                    pill.open.retain(|one| *one != place);
                    pill.listen();
                }
                ToPill::Click { button: PointerButton::Middle, .. } => {
                    let output = pill.graph.output().map(|out| out.id);
                    pill.change(&bar, output, |out| out.muted = !out.muted)?;
                }
                ToPill::Action { place, action, value } => pill.act(&bar, &place, &action, value)?,
                _ => {}
            },
        }
    }
}

impl Pill {
    fn set(&mut self, instances: &BTreeMap<String, Settings>) {
        let on = |settings: &Settings, key| settings.get(key).and_then(|on| on.as_bool()).unwrap_or(true);
        let entry = |settings: &Settings| Entry {
            osd: on(settings, "osd"),
            level: on(settings, "level"),
            step: number(settings, "step", 1..=25) as f64 / 100.0,
            most: number(settings, "most", 100..=150) as f64 / 100.0,
        };
        self.entries = instances.iter().map(|(name, settings)| (name.clone(), entry(settings))).collect();
        self.sent.retain(|(name, _), _| instances.contains_key(name));
        self.open.retain(|place| instances.contains_key(&place.instance));
        self.listen();
    }

    fn act(&mut self, bar: &Bar, place: &Place, action: &str, value: Option<Value>) -> io::Result<()> {
        let Some(&Entry { step, most, .. }) = self.entries.get(&place.instance) else { return Ok(()) };
        let number = if let Some(Value::Number(number)) = value { number } else { 0.0 };
        let louder = |sound: &mut Node| {
            sound.muted = false;
            sound.set_volume((sound.volume() + number * step).clamp(0.0, most));
        };
        if action == "step" {
            let output = self.graph.output().map(|out| out.id);
            return self.change(bar, output, louder);
        }
        let Some((action, Ok(id))) = action.split_once(':').map(|(action, id)| (action, id.parse())) else {
            return Ok(());
        };
        match action {
            "step" => self.change(bar, Some(id), louder),
            "volume" => self.change(bar, Some(id), |sound| {
                sound.muted = false;
                sound.set_volume((number / 100.0).clamp(0.0, 1.0));
            }),
            "mute" => self.change(bar, Some(id), |sound| sound.muted = !sound.muted),
            "choose" => {
                self.changer.run(id, choose(id));
                Ok(())
            }
            _ => Ok(()),
        }
    }

    fn change(&mut self, bar: &Bar, id: Option<u32>, how: impl FnOnce(&mut Node)) -> io::Result<()> {
        let Some(mut sound) = id.and_then(|id| self.graph.get(id)).cloned() else { return Ok(()) };
        how(&mut sound);
        let id = sound.id;
        self.changer.run(id, self.graph.set(sound, now()));
        self.changed(bar)
    }

    /// The sound is another: it's shown, also where the bar can't be seen.
    fn changed(&mut self, bar: &Bar) -> io::Result<()> {
        for (told, sound) in self.told.iter_mut().zip([self.graph.output(), self.graph.input()]) {
            let new = sound.map(|s| (s.id, (s.volume() * 100.0).round() as i64, s.muted));
            let before = std::mem::replace(told, new);
            // (another device, or the first there is, isn't a change of its volume)
            let same = before.zip(new).is_some_and(|(before, new)| before.0 == new.0 && before != new);
            if let Some(sound) = sound.filter(|_| same && self.entries.values().any(|entry| entry.osd)) {
                bar.send(&view::indicator(&self.words, sound))?;
            }
        }
        self.listen();
        self.show(bar)
    }

    /// To how loud the microphone is, while that's shown.
    fn listen(&mut self) {
        let wanted = !self.open.is_empty() && self.graph.input().is_some_and(|input| !input.muted);
        if !wanted {
            self.heard = None;
        } else if self.heard.is_none() {
            self.heard = Level::start(self.waker.clone())
                .inspect_err(|e| eprintln!("the microphone's level: pw-record: {e}"))
                .ok();
        }
    }

    fn level(&self) -> f64 {
        self.heard.as_ref().map_or(0.0, Level::now)
    }

    fn show(&mut self, bar: &Bar) -> io::Result<()> {
        for (instance, entry) in &self.entries {
            let tab = view::tab(&self.graph, &self.words, entry.level);
            let card = view::card(&self.graph, &self.words, self.level());
            for (part, view) in [(Part::Tab, tab), (Part::Peek, card)] {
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

    /// Only the microphone's level is another.
    fn show_level(&mut self, bar: &Bar) -> io::Result<()> {
        if self.heard.is_none() || self.graph.all(What::Input).next().is_none() {
            return Ok(());
        }
        let level = view::level(self.level());
        for ((instance, part), view) in &mut self.sent {
            if *part == Part::Peek && view.update(vec![level.clone()]).is_ok() {
                let place = Place::of(instance.clone());
                bar.send(&FromPill::Update { place, part: *part, nodes: vec![level.clone()] })?;
            }
        }
        Ok(())
    }
}
