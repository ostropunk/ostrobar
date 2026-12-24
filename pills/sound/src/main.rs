//! Controls the volume of the output, the microphone and the apps that play sound. The wheel on the tab
//! changes the volume, and the middle button mutes it. If the bar can't be seen, a change is shown on the
//! screen instead.

mod pipewire;
mod view;

use ostrobar_pill::{
    Bar, LatestCommandRunner, Program, SentViews, Settings, Start, Texts, Waker, is_on, load_texts, now,
    number_setting, run,
};
use ostrobar_protocol::{
    message::{Place, PointerButton, ToPill, Value},
    view::Part,
};
use pipewire::{Follower, Graph, Level, Node, Said, choose};
use std::{collections::BTreeMap, io, process::ExitCode};

struct Entry {
    osd: bool,
    level: bool,
    /// How much one step of the wheel changes the volume, as a share: 0.05 is 5 %.
    step: f64,
    /// The highest volume that the wheel can set, as a share: 1.5 is 150 %.
    most: f64,
}

/// What is remembered about a device to notice a change: its id, its volume in percent, and whether it is
/// muted.
type Told = Option<(u32, i64, bool)>;

struct Pill {
    words: Texts,
    entries: BTreeMap<String, Entry>,
    follower: Follower,
    graph: Graph,
    changer: LatestCommandRunner<u32>,
    waker: Waker,
    /// The places where the pill's card is open. Only then is the microphone listened to.
    open: Vec<Place>,
    heard: Option<Level>,
    /// The last known state of the output and of the microphone.
    told: [Told; 2],
    sent: SentViews,
}

fn main() -> ExitCode {
    run::<Pill>()
}

impl Program for Pill {
    fn start(bar: &Bar, Start { instances, surroundings, waker, .. }: Start) -> io::Result<Self> {
        bar.hello(&[], Vec::new())?;
        Ok(Self {
            words: load_texts(&surroundings),
            entries: entries(&instances),
            follower: Follower::start(waker.clone()),
            graph: Graph::default(),
            changer: LatestCommandRunner::start(),
            waker,
            open: Vec::new(),
            heard: None,
            told: [None; 2],
            sent: SentViews::default(),
        })
    }

    fn handle_message(&mut self, _: &Bar, message: ToPill) -> io::Result<()> {
        match message {
            ToPill::Settings { instances } => {
                self.entries = entries(&instances);
                self.sent.retain_entries(&instances);
                self.open.retain(|place| instances.contains_key(&place.instance));
            }
            ToPill::Surroundings { surroundings } => self.words = load_texts(&surroundings),
            ToPill::Opened { place, .. } if !self.open.contains(&place) => self.open.push(place),
            ToPill::Closed { place, .. } => self.open.retain(|one| *one != place),
            ToPill::Click { button: PointerButton::Middle, .. } => {
                self.change(self.graph.output().map(|out| out.id), |out| out.muted = !out.muted);
            }
            ToPill::Action { place, action, value } => self.act(&place, &action, value),
            _ => {}
        }
        Ok(())
    }

    fn update(&mut self, bar: &Bar) -> io::Result<()> {
        self.graph.look(now());
        while let Some(said) = self.follower.take() {
            match said {
                Said::Anew => self.graph = Graph::default(),
                Said::Objects(objects) => self.graph.take(objects),
            }
        }
        self.indicate(bar)?;
        self.listen();
        self.show(bar)
    }

    fn next_wake(&self) -> Option<i64> {
        self.graph.done_by()
    }
}

fn entries(instances: &BTreeMap<String, Settings>) -> BTreeMap<String, Entry> {
    let entry = |settings| Entry {
        osd: is_on(settings, "osd"),
        level: is_on(settings, "level"),
        step: number_setting(settings, "step", 1..=25) as f64 / 100.0,
        most: number_setting(settings, "most", 100..=150) as f64 / 100.0,
    };
    instances.iter().map(|(name, settings)| (name.clone(), entry(settings))).collect()
}

impl Pill {
    fn act(&mut self, place: &Place, action: &str, value: Option<Value>) {
        let Some(&Entry { step, most, .. }) = self.entries.get(&place.instance) else { return };
        let number = if let Some(Value::Number(number)) = value { number } else { 0.0 };
        let louder = |sound: &mut Node| {
            sound.muted = false;
            sound.set_volume((sound.volume() + number * step).clamp(0.0, most));
        };
        if action == "step" {
            return self.change(self.graph.output().map(|out| out.id), louder);
        }
        let Some((action, Ok(id))) = action.split_once(':').map(|(action, id)| (action, id.parse())) else {
            return;
        };
        match action {
            "step" => self.change(Some(id), louder),
            "volume" => self.change(Some(id), |sound| {
                sound.muted = false;
                sound.set_volume((number / 100.0).clamp(0.0, 1.0));
            }),
            "mute" => self.change(Some(id), |sound| sound.muted = !sound.muted),
            "choose" => self.changer.run(id, choose(id)),
            _ => {}
        }
    }

    fn change(&mut self, id: Option<u32>, how: impl FnOnce(&mut Node)) {
        let Some(mut sound) = id.and_then(|id| self.graph.get(id)).cloned() else { return };
        how(&mut sound);
        self.changer.run(sound.id, self.graph.set(sound, now()));
    }

    /// Shows a changed volume on the screen, for when the bar can't be seen.
    fn indicate(&mut self, bar: &Bar) -> io::Result<()> {
        for (told, sound) in self.told.iter_mut().zip([self.graph.output(), self.graph.input()]) {
            let new = sound.map(|s| (s.id, (s.volume() * 100.0).round() as i64, s.muted));
            let before = std::mem::replace(told, new);
            // If there is another device now, or the first one, its volume hasn't changed.
            let same = before.zip(new).is_some_and(|(before, new)| before.0 == new.0 && before != new);
            if let Some(sound) = sound.filter(|_| same && self.entries.values().any(|entry| entry.osd)) {
                bar.send(&view::indicator(&self.words, sound))?;
            }
        }
        Ok(())
    }

    /// Measures how loud the microphone is, but only while a card shows it.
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

    fn show(&mut self, bar: &Bar) -> io::Result<()> {
        let level = self.heard.as_ref().map_or(0.0, Level::now);
        // This level changes many times a second, so it is sent by itself. Usually nothing else has changed.
        self.sent.update(bar, Part::Peek, &view::level(level))?;
        for (instance, entry) in &self.entries {
            let tab = view::tab(&self.graph, &self.words, entry.level);
            let card = view::card(&self.graph, &self.words, level);
            self.sent.show(bar, &Place::of(instance.clone()), [(Part::Tab, tab), (Part::Peek, card)])?;
        }
        Ok(())
    }
}
