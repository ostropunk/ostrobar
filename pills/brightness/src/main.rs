//! Controls the brightness of the screen and of the keyboard's light. The user changes it with the wheel,
//! with the sliders on the card, or with commands bound to keys. Other pills can also set the screen's
//! brightness.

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

/// How often the lights are read again while the pill is visible, in milliseconds. Another program may have
/// changed them.
const AGAIN: i64 = 5_000;
/// How long it takes until a light has reached the level it was set to, in milliseconds.
const SETTLES: i64 = 500;
/// How long the tab shows the keyboard's light after its key was pressed, in milliseconds.
const MOMENT: i64 = 1_500;
/// The type of what other pills send here. The data is a whole number of percent.
const KIND: &str = "brightness";

struct Pill {
    words: Words,
    /// Each entry, and whether a change is also shown on the screen when the bar can't be seen.
    entries: BTreeMap<String, bool>,
    /// How much one step changes the brightness, in percent.
    step: f64,
    lights: Lights,
    changer: Changer<Which>,
    /// Readings of the lights. Each result includes the time when the reading began.
    reading: Work<(i64, Option<Lights>)>,
    reads: bool,
    read_at: i64,
    set_at: i64,
    seen: bool,
    /// The tab shows the keyboard's light until this time. None if it shows the screen's brightness as usual.
    moment: Option<i64>,
    /// Other pills have been told that there is a screen whose brightness they can set.
    offered: bool,
    /// The screen's brightness before another pill changed it, in percent. The key is the id of what that
    /// pill sent.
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
                // The bar leaves the slider where the user let go of it, even if the light can't go that far.
                // Send the card again to correct it.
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
            // A light that was set in the meantime is newer than what was read, so such a reading is ignored.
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

/// Returns each entry with whether a change is also shown when the bar can't be seen, and the step from the
/// first entry.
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

    // ── reading the lights ──

    /// Returns when to read the lights again. Returns None while the pill can't be seen, while a reading is
    /// under way, or if the computer has no lights.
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

    // ── changing the lights ──

    /// Changes a light. Returns false if the computer doesn't have it.
    fn change(&mut self, which: Which, how: impl FnOnce(&mut Light)) -> bool {
        let Some(light) = self.lights.get_mut(which) else { return false };
        how(light);
        self.changer.run(which, light.program());
        self.set_at = now();
        true
    }

    /// Runs a command, which is usually bound to a key. The new level is also shown on the screen, for when
    /// the bar can't be seen, if an entry asks for that. Returns whether the command worked, and the answer
    /// to it.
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

    /// The answer to the command `brightness get`.
    fn said(&self) -> String {
        let one = |(which, name)| Some(format!("{name} {}", self.percent(self.lights.get(which)?)));
        let all = [(Which::Screen, "screen"), (Which::Keyboard, "keyboard")];
        let all: Vec<_> = all.into_iter().filter_map(one).collect();
        if all.is_empty() { "no light".into() } else { all.join(" · ") }
    }

    /// Sets the screen's brightness for another pill. The old brightness is kept, and comes back when that
    /// pill withdraws what it sent.
    fn receive(&mut self, id: String, parcel: &Parcel) -> Option<String> {
        let to = parcel.data.parse::<u8>().ok().filter(|to| parcel.kind == KIND && (1..=100).contains(to))?;
        let before = self.lights.screen.as_ref().map(Light::percent)?;
        self.before.entry(id).or_insert(before);
        file::keep(&self.file, &self.before);
        self.change(Which::Screen, |light| light.set(to.into()));
        self.lights.screen.as_ref().map(|light| self.percent(light))
    }

    // ── showing the lights ──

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

    /// Returns None if the computer has no lights.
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
        // In a table, the sliders start at the same place even if the icons have different widths.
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
