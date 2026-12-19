//! The screen's brightness and the keyboard's light: with the wheel, the card's sliders, commands for the keys, and for other pills.

mod light;

use light::{Light, Lights, Which};
use ostrobar_pill::{
    Bar, Changer, Program, Sent, Settings, Start, Words, Work, file, first_of, is_on, now, number,
    parts::{glyph, line, text, view},
    run, words,
};
use ostrobar_protocol::{
    look::{CardWidth, TextSize},
    message::{FromPill, Parcel, Place, Receiver, ToPill, Value},
    node::{Kind, Node},
    view::{Part, View},
};
use std::{collections::BTreeMap, io, path::PathBuf, process::ExitCode};

/// Something else may change them: they're read again this often while the pill is seen, in milliseconds.
const AGAIN: i64 = 5_000;
/// One that was set is there by then.
const SETTLES: i64 = 500;
/// The keyboard's light shows on the tab this long after its key.
const MOMENT: i64 = 1_500;
/// What other pills send, a whole number of %.
const KIND: &str = "brightness";

struct Pill {
    words: Words,
    /// Each entry, and whether a change shows where the bar can't be seen.
    entries: BTreeMap<String, bool>,
    /// In %.
    step: f64,
    lights: Lights,
    changer: Changer<Which>,
    /// Each tells when it began.
    reading: Work<(i64, Option<Lights>)>,
    reads: bool,
    read_at: i64,
    set_at: i64,
    seen: bool,
    /// The keyboard's light is on the tab until then.
    moment: Option<i64>,
    /// Others are told that there's a screen to set.
    offered: bool,
    /// What the screen was at before another pill set it, in %, by what that sent.
    before: BTreeMap<String, f64>,
    file: PathBuf,
    sent: Sent,
}

fn main() -> ExitCode {
    run::<Pill>()
}

impl Program for Pill {
    fn start(bar: &Bar, Start { instances, surroundings, folder, waker }: Start) -> io::Result<Self> {
        let file = folder.join("brightness.json");
        let (entries, step) = entries(&instances);
        let mut pill = Self {
            words: words(&surroundings),
            entries,
            step,
            lights: Lights::default(),
            changer: Changer::start(),
            reading: Work::new(waker),
            reads: false,
            read_at: 0,
            set_at: 0,
            seen: false,
            moment: None,
            offered: false,
            before: file::read(&file),
            file,
            sent: Sent::default(),
        };
        pill.greet(bar)?;
        pill.read();
        Ok(pill)
    }

    fn hear(&mut self, bar: &Bar, message: ToPill) -> io::Result<()> {
        match message {
            ToPill::Settings { instances } => {
                (self.entries, self.step) = entries(&instances);
                self.sent.retain_entries(&instances);
            }
            ToPill::Surroundings { surroundings } => {
                self.words = words(&surroundings);
                self.greet(bar)?;
            }
            ToPill::Seen { seen } => self.seen = seen,
            ToPill::Opened { .. } => self.read(),
            ToPill::Action { action, value: Some(Value::Number(number)), .. } => {
                let (what, which) = action.split_once(':').unwrap_or((&action, ""));
                let which = match which {
                    "keyboard" => Which::Keyboard,
                    "" if self.lights.screen.is_none() => Which::Keyboard,
                    _ => Which::Screen,
                };
                let step = self.step;
                self.change(
                    which,
                    |light| {
                        if what == "step" { light.step(number, step) } else { light.set(number) }
                    },
                );
                // (a slider is where it was let go, also when the light goes no further)
                self.sent.forget(Part::Peek);
            }
            ToPill::Call { request, command, args } => {
                let (known, said) = self.call(bar, &command, &args)?;
                bar.reply(request, known, said)?;
            }
            ToPill::Parcel { request, id, parcel, .. } => {
                let info = self.receive(id, &parcel);
                bar.send(&FromPill::Receipt { request, info, why: String::new() })?;
            }
            ToPill::Withdraw { id, .. } => {
                if let Some(before) = self.before.remove(&id) {
                    file::keep(&self.file, &self.before);
                    self.change(Which::Screen, |light| light.set(before));
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn follow(&mut self, bar: &Bar) -> io::Result<()> {
        self.moment.take_if(|until| *until <= now());
        while let Some((began, read)) = self.reading.take() {
            self.reads = false;
            // (one that was set meanwhile is newer than what was read)
            if let Some(lights) = read.filter(|_| began >= self.set_at + SETTLES || self.set_at == 0) {
                self.lights = lights;
            }
        }
        if self.read_due().is_some_and(|due| due <= now()) {
            self.read();
        }
        if self.offered != self.lights.screen.is_some() {
            self.offered = !self.offered;
            self.greet(bar)?;
        }
        self.show(bar)
    }

    fn wakes(&self) -> Option<i64> {
        [self.read_due(), self.moment].into_iter().flatten().min()
    }
}

/// Each with whether a change shows where the bar can't be seen; and the first one's step.
fn entries(instances: &BTreeMap<String, Settings>) -> (BTreeMap<String, bool>, f64) {
    let osd = instances.iter().map(|(name, settings)| (name.clone(), is_on(settings, "osd")));
    (osd.collect(), number(first_of(instances), "step", 1..=25) as f64)
}

impl Pill {
    fn t(&self, key: &str) -> String {
        self.words.t(key, &[])
    }

    fn percent(&self, light: &Light) -> String {
        self.words.t("percent", &[("n", light.percent().into())])
    }

    fn greet(&self, bar: &Bar) -> io::Result<()> {
        let screen = Receiver {
            id: "brightness.screen".into(),
            types: vec![KIND.into()],
            questions: Vec::new(),
            label: self.t("brightness"),
            icon: "monitor".into(),
            shows: false,
        };
        let receivers = if self.offered { vec![screen] } else { Vec::new() };
        bar.hello(&["up", "down", "keyboardUp", "keyboardDown", "set", "get"], receivers)
    }

    // ── reading them ──

    /// When to read them again. (On a computer with none it isn't seen.)
    fn read_due(&self) -> Option<i64> {
        let there = self.lights != Lights::default();
        (self.seen && there && !self.reads).then(|| (self.read_at + AGAIN).max(self.set_at + SETTLES))
    }

    fn read(&mut self) {
        if !self.reads {
            self.reads = true;
            self.read_at = now();
            let began = self.read_at;
            self.reading.start(move || (began, light::read()));
        }
    }

    // ── changing them ──

    /// False: there's none.
    fn change(&mut self, which: Which, how: impl FnOnce(&mut Light)) -> bool {
        let Some(light) = self.lights.get_mut(which) else { return false };
        how(light);
        self.changer.run(which, light.program());
        self.set_at = now();
        true
    }

    /// As a key does: what it's at shows, also where the bar can't be seen.
    fn call(&mut self, bar: &Bar, command: &str, args: &[String]) -> io::Result<(bool, String)> {
        let (which, steps) = match command {
            "up" => (Which::Screen, 1.0),
            "down" => (Which::Screen, -1.0),
            "keyboardUp" => (Which::Keyboard, 1.0),
            "keyboardDown" => (Which::Keyboard, -1.0),
            "set" => (Which::Screen, 0.0),
            "get" => return Ok((true, self.said())),
            _ => return Ok((false, String::new())),
        };
        let to = args.first().and_then(|to| to.parse().ok()).filter(|to| (0.0..=100.0).contains(to));
        if command == "set" && to.is_none() {
            return Ok((false, "0 to 100".into()));
        }
        if which == Which::Keyboard {
            self.moment = Some(now() + MOMENT);
        }
        let step = self.step;
        let there = self.change(which, |light| match to {
            Some(to) if command == "set" => light.set(to),
            _ => light.step(steps, step),
        });
        if let Some(light) = self.lights.get(which).filter(|_| self.entries.values().any(|osd| *osd)) {
            let (icon, text) = (icon(which, light), self.percent(light));
            bar.send(&FromPill::Indicate { icon, level: light.percent() / 100.0, text, off: false })?;
        }
        Ok((there, if there { String::new() } else { "no light".into() }))
    }

    /// For `brightness get`.
    fn said(&self) -> String {
        let one = |(which, name)| Some(format!("{name} {}", self.percent(self.lights.get(which)?)));
        let all = [(Which::Screen, "screen"), (Which::Keyboard, "keyboard")];
        let all: Vec<_> = all.into_iter().filter_map(one).collect();
        if all.is_empty() { "no light".into() } else { all.join(" · ") }
    }

    /// The screen, set by another pill until that takes it back.
    fn receive(&mut self, id: String, parcel: &Parcel) -> Option<String> {
        let to = parcel.data.parse::<u8>().ok().filter(|to| parcel.kind == KIND && (1..=100).contains(to))?;
        let before = self.lights.screen.as_ref().map(Light::percent)?;
        self.before.entry(id).or_insert(before);
        file::keep(&self.file, &self.before);
        self.change(Which::Screen, |light| light.set(to.into()));
        self.lights.screen.as_ref().map(|light| self.percent(light))
    }

    // ── what's shown ──

    fn show(&mut self, bar: &Bar) -> io::Result<()> {
        for instance in self.entries.keys() {
            let place = Place::of(instance.clone());
            match self.tab() {
                Some(tab) => self.sent.show(bar, &place, [(Part::Tab, tab), (Part::Peek, self.card())])?,
                None => self.sent.hide(bar, &place)?,
            }
        }
        Ok(())
    }

    /// None: there's no light.
    fn tab(&self) -> Option<View> {
        let first = if self.moment.is_some() { Which::Keyboard } else { Which::Screen };
        let (which, light) = [first, Which::Screen, Which::Keyboard]
            .into_iter()
            .find_map(|one| Some((one, self.lights.get(one)?)))?;
        let percent = self.percent(light);
        let name = match which {
            Which::Screen => format!("{}, {percent}", self.t("brightness")),
            Which::Keyboard => format!("{}, {}, {percent}", self.t("brightness"), self.t("keyboard")),
        };
        let parts =
            vec![glyph(&icon(which, light), TextSize::Body, "text"), text(percent, TextSize::Body, "text")];
        Some(view(line(1.5, parts).wheel("step"), name, CardWidth::S))
    }

    fn card(&self) -> View {
        let row = |(which, key, label)| {
            let light = self.lights.get(which)?;
            let slider = Kind::Slider {
                label: self.t(label),
                value: light.percent(),
                min: light.least(),
                max: 100.0,
                step: 1.0,
                text: Some(self.percent(light)),
                color: None,
                live: true,
                action: format!("set:{key}"),
            };
            let slider = Node::from(slider).id(key).wheel(format!("step:{key}")).grow();
            Some(line(1.5, vec![glyph(&icon(which, light), TextSize::Medium, "text"), slider]))
        };
        let all = [(Which::Screen, "screen", "screen"), (Which::Keyboard, "keyboard", "keyboard")];
        // (a table: the sliders start at the same place, whatever the icons' width)
        let children = all.into_iter().filter_map(row).collect();
        view(Kind::Table { gap: 1.5, children }.into(), self.t("brightness"), CardWidth::S)
    }
}

fn icon(which: Which, light: &Light) -> String {
    match which {
        Which::Screen => format!("brightness.{}", light.percent()),
        Which::Keyboard => "keyboardLight".into(),
    }
}
