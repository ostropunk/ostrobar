//! The screen's brightness and the keyboard's light: with the wheel, the card's sliders, commands for the keys, and for other pills.

mod light;

use light::{Light, Lights, Which};
use ostrobar_pill::{
    Bar, Changer, Next, Settings, Waker, Words, Work, file, now, number,
    parts::{glyph, line, text},
    words,
};
use ostrobar_protocol::{
    look::{CardWidth, TextSize},
    message::{FromPill, Parcel, Place, Receiver, Surroundings, ToPill, Value},
    node::{Kind, Node},
    view::{Part, Style, View},
};
use std::{collections::BTreeMap, io, path::PathBuf};

/// Something else may change them: they're read again this often while the pill is seen, in milliseconds.
const AGAIN: i64 = 5_000;
/// One that was set is there by then.
const SETTLES: i64 = 500;
/// The keyboard's light shows on the tab this long after its key.
const MOMENT: i64 = 1_500;
/// What other pills send, a whole number of %.
const KIND: &str = "brightness";

struct Pill {
    surroundings: Surroundings,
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
}

fn main() -> io::Result<()> {
    let mut bar = Bar::connect();
    let mut pill = Pill::new(bar.waker()?);
    loop {
        match bar.next_by(pill.wakes())? {
            Next::End => return Ok(()),
            Next::Time => pill.look(&bar)?,
            Next::Message(message) => match *message {
                ToPill::Hello { instances, surroundings, state_dir, .. } => {
                    pill.file = PathBuf::from(state_dir).join("brightness.json");
                    pill.before = file::read(&pill.file);
                    pill.words = words(&surroundings);
                    pill.surroundings = surroundings;
                    pill.set_entries(&instances);
                    pill.greet(&bar)?;
                    pill.show(&bar)?;
                    pill.read();
                }
                ToPill::Settings { instances } => {
                    pill.set_entries(&instances);
                    pill.show(&bar)?;
                }
                ToPill::Surroundings { surroundings } if surroundings != pill.surroundings => {
                    pill.words = words(&surroundings);
                    pill.surroundings = surroundings;
                    pill.greet(&bar)?;
                    pill.show(&bar)?;
                }
                ToPill::Seen { seen } => pill.seen = seen,
                ToPill::Opened { .. } => pill.read(),
                ToPill::Action { action, value: Some(Value::Number(number)), .. } => {
                    let (what, which) = action.split_once(':').unwrap_or((&action, ""));
                    let which = match which {
                        "keyboard" => Which::Keyboard,
                        "" if pill.lights.screen.is_none() => Which::Keyboard,
                        _ => Which::Screen,
                    };
                    let step = pill.step;
                    pill.change(&bar, which, |light| {
                        if what == "step" { light.step(number, step) } else { light.set(number) }
                    })?;
                }
                ToPill::Call { request, command, args } => {
                    let (known, said) = pill.call(&bar, &command, &args)?;
                    bar.reply(request, known, said)?;
                }
                ToPill::Parcel { request, id, parcel, .. } => {
                    let info = pill.receive(&bar, id, &parcel)?;
                    bar.send(&FromPill::Receipt { request, info, why: String::new() })?;
                }
                ToPill::Withdraw { id, .. } => {
                    if let Some(before) = pill.before.remove(&id) {
                        file::keep(&pill.file, &pill.before);
                        pill.change(&bar, Which::Screen, |light| light.set(before))?;
                    }
                }
                _ => {}
            },
        }
    }
}

impl Pill {
    fn new(waker: Waker) -> Self {
        let surroundings = Surroundings::default();
        Self {
            words: words(&surroundings),
            surroundings,
            entries: BTreeMap::new(),
            step: 0.0,
            lights: Lights::default(),
            changer: Changer::start(),
            reading: Work::new(waker),
            reads: false,
            read_at: 0,
            set_at: 0,
            seen: false,
            moment: None,
            offered: false,
            before: BTreeMap::new(),
            file: PathBuf::new(),
        }
    }

    fn set_entries(&mut self, instances: &BTreeMap<String, Settings>) {
        let osd = |settings: &Settings| settings.get("osd").and_then(|on| on.as_bool()).unwrap_or(true);
        self.entries = instances.iter().map(|(name, settings)| (name.clone(), osd(settings))).collect();
        self.step = instances.values().next().map_or(0.0, |settings| number(settings, "step", 1..=25) as f64);
    }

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

    fn wakes(&self) -> Option<i64> {
        [self.read_due(), self.moment].into_iter().flatten().min()
    }

    fn read(&mut self) {
        if !self.reads {
            self.reads = true;
            self.read_at = now();
            let began = self.read_at;
            self.reading.start(move || (began, light::read()));
        }
    }

    fn look(&mut self, bar: &Bar) -> io::Result<()> {
        let mut changed = self.moment.take_if(|until| *until <= now()).is_some();
        while let Some((began, read)) = self.reading.take() {
            self.reads = false;
            // (one that was set meanwhile is newer than what was read)
            if let Some(lights) = read.filter(|_| began >= self.set_at + SETTLES || self.set_at == 0) {
                changed |= lights != self.lights;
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
        if changed { self.show(bar) } else { Ok(()) }
    }

    // ── changing them ──

    /// False: there's none.
    fn change(&mut self, bar: &Bar, which: Which, how: impl FnOnce(&mut Light)) -> io::Result<bool> {
        let Some(light) = self.lights.get_mut(which) else { return Ok(false) };
        how(light);
        self.changer.run(which, light.program());
        self.set_at = now();
        self.show(bar)?;
        Ok(true)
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
        let there = self.change(bar, which, |light| match to {
            Some(to) if command == "set" => light.set(to),
            _ => light.step(steps, step),
        })?;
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
    fn receive(&mut self, bar: &Bar, id: String, parcel: &Parcel) -> io::Result<Option<String>> {
        let to = parcel.data.parse::<u8>().ok().filter(|to| parcel.kind == KIND && (1..=100).contains(to));
        let (Some(to), Some(before)) = (to, self.lights.screen.as_ref().map(Light::percent)) else {
            return Ok(None);
        };
        self.before.entry(id).or_insert(before);
        file::keep(&self.file, &self.before);
        self.change(bar, Which::Screen, |light| light.set(to.into()))?;
        Ok(self.lights.screen.as_ref().map(|light| self.percent(light)))
    }

    // ── what's shown ──

    fn show(&self, bar: &Bar) -> io::Result<()> {
        for instance in self.entries.keys() {
            let place = Place::of(instance.clone());
            let Some(tab) = self.tab() else {
                bar.send(&FromPill::Hide { place })?;
                continue;
            };
            for (part, view) in [(Part::Tab, tab), (Part::Peek, self.card())] {
                bar.send(&FromPill::Show { place: place.clone(), part, view })?;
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
        Some(view(line(1.5, parts).wheel("step"), name))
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
        view(Kind::Table { gap: 1.5, children }.into(), self.t("brightness"))
    }
}

fn icon(which: Which, light: &Light) -> String {
    match which {
        Which::Screen => format!("brightness.{}", light.percent()),
        Which::Keyboard => "keyboardLight".into(),
    }
}

fn view(root: Node, name: String) -> View {
    View { root, name, width: CardWidth::S, style: Style::Card, focus: None }
}
