//! The computer's load: the CPU and the memory on the bar, and all the rest in the card, read only while that's open.

mod computer;
mod gpu;
mod processes;
mod view;

use computer::Computer;
use gpu::{Gpu, Nvidia};
use ostrobar_pill::{Bar, Next, Settings, Units, Waker, Words, now, number, words};
use ostrobar_protocol::{
    message::{FromPill, Place, Surroundings, ToPill},
    view as show,
};
use processes::Processes;
use std::{
    collections::{BTreeMap, HashSet},
    io,
    path::Path,
};
use view::{Load, Part};

/// What the graphs show, in seconds.
const GRAPHS: i64 = 120;
/// How long after a card is opened the processes are read for the second time, in ms: what they use is the difference.
const SOON: i64 = 500;

struct Entry {
    show: Vec<Part>,
    units: Units,
}

struct System {
    surroundings: Surroundings,
    words: Words,
    instances: BTreeMap<String, Settings>,
    entries: BTreeMap<String, Entry>,
    /// Seconds between readings.
    every: i64,
    computer: Computer,
    processes: Processes,
    nvidia: Option<Nvidia>,
    gpu: Option<Gpu>,
    seen: bool,
    open: HashSet<Place>,
    /// When it's read next, and the processes by themselves.
    next: Option<i64>,
    soon: Option<i64>,
}

fn main() -> io::Result<()> {
    let mut bar = Bar::connect();
    let waker = bar.waker()?;
    let surroundings = Surroundings::default();
    let mut pill = System {
        words: words(&surroundings),
        surroundings,
        instances: BTreeMap::new(),
        entries: BTreeMap::new(),
        every: 1,
        computer: Computer::new(Path::new("/")),
        processes: Processes::default(),
        nvidia: None,
        gpu: None,
        seen: false,
        open: HashSet::new(),
        next: None,
        soon: None,
    };
    loop {
        match bar.next_by(pill.next.into_iter().chain(pill.soon).min())? {
            Next::End => return Ok(()),
            Next::Time => pill.look(),
            Next::Message(message) => {
                if !pill.hear(&bar, *message, &waker)? {
                    continue;
                }
            }
        }
        pill.show(&bar)?;
    }
}

impl System {
    /// Whether there's something else to show.
    fn hear(&mut self, bar: &Bar, message: ToPill, waker: &Waker) -> io::Result<bool> {
        match message {
            ToPill::Hello { instances, surroundings, .. } => {
                bar.hello(&["get"], Vec::new())?;
                self.surroundings = surroundings;
                self.instances = instances;
                self.set();
                self.read();
            }
            ToPill::Settings { instances } => {
                self.instances = instances;
                self.set();
            }
            ToPill::Surroundings { surroundings } if surroundings != self.surroundings => {
                self.surroundings = surroundings;
                self.set();
            }
            ToPill::Seen { seen } => {
                self.seen = seen;
                // (at once, and then time after time)
                self.next = seen.then(now);
            }
            // (its numbers are as they are now when it opens)
            ToPill::Prepare { .. } if self.open.is_empty() => return Ok(true),
            ToPill::Opened { place, .. } => {
                if self.open.is_empty() {
                    self.processes.read();
                    self.computer.read_disks();
                    self.soon = Some(now() + SOON);
                    // (without its tool there's none of NVIDIA's)
                    self.nvidia = Nvidia::start(self.every, waker.clone()).ok();
                    self.find_gpu();
                }
                self.open.insert(place);
            }
            ToPill::Closed { place, .. } => {
                self.open.remove(&place);
                if self.open.is_empty() {
                    (self.processes, self.nvidia, self.gpu) = (Processes::default(), None, None);
                    self.soon = None;
                }
            }
            ToPill::Call { request, command, .. } => {
                let units = self.entries.values().next().map(|entry| entry.units).unwrap_or_default();
                bar.reply(request, command == "get", self.load(units).said())?;
                return Ok(false);
            }
            _ => return Ok(false),
        }
        Ok(true)
    }

    fn set(&mut self) {
        self.words = words(&self.surroundings);
        let entry = |settings: &Settings| {
            let parts = settings.get("show").and_then(|show| show.as_array()).into_iter().flatten();
            Entry {
                show: parts.filter_map(|part| Part::named(part.as_str()?)).collect(),
                units: Units::new(&self.surroundings, settings),
            }
        };
        self.entries =
            self.instances.iter().map(|(name, settings)| (name.clone(), entry(settings))).collect();
        self.open.retain(|place| self.instances.contains_key(&place.instance));
        // (read as often as the one that wants it most)
        self.every = self.instances.values().map(|one| number(one, "interval", 1..=60)).min().unwrap_or(1);
    }

    fn keeps(&self) -> usize {
        (GRAPHS / self.every).max(2) as usize
    }

    fn read(&mut self) {
        self.computer.read(self.keeps());
    }

    /// Something was to be done by now, or the GPU has told of itself.
    fn look(&mut self) {
        let now = now();
        if self.next.is_some_and(|next| next <= now) {
            self.next = Some(now + self.every * 1000);
            self.read();
            if !self.open.is_empty() {
                self.computer.read_disks();
                // (not twice in a moment: there'd be next to nothing between them)
                if self.soon.is_none() {
                    self.processes.read();
                }
            }
        }
        if self.soon.is_some_and(|soon| soon <= now) {
            self.soon = None;
            self.processes.read();
        }
        if !self.open.is_empty() {
            self.find_gpu();
        }
    }

    /// NVIDIA's as its tool says, else what the kernel does.
    fn find_gpu(&mut self) {
        let kernels =
            || Some(Gpu { name: "GPU".into(), load: Some(self.computer.gpu_load()?), ..Gpu::default() });
        self.gpu = self.nvidia.as_ref().and_then(Nvidia::now).or_else(kernels);
    }

    fn load(&self, units: Units) -> Load<'_> {
        Load {
            words: &self.words,
            units,
            computer: &self.computer,
            processes: &self.processes,
            gpu: self.gpu.as_ref(),
            keeps: self.keeps(),
        }
    }

    fn show(&self, bar: &Bar) -> io::Result<()> {
        for (instance, entry) in &self.entries {
            let load = self.load(entry.units);
            for (part, view) in [(show::Part::Tab, load.tab(&entry.show)), (show::Part::Peek, load.card())] {
                bar.send(&FromPill::Show { place: Place::of(instance.clone()), part, view })?;
            }
        }
        Ok(())
    }
}
