//! Shows the computer's load. The tab has the CPU and the memory. The card has everything else, which is only
//! read while the card is open.

mod computer;
mod gpu;
mod processes;
mod view;

use computer::Computer;
use gpu::{Gpu, Nvidia};
use ostrobar_pill::{
    Bar, Program, Sent, Settings, Start, Units, Waker, Words, list_of, now, number, run, words,
};
use ostrobar_protocol::{
    message::{Place, Surroundings, ToPill},
    view as show,
};
use processes::Processes;
use std::{
    collections::{BTreeMap, HashSet},
    io,
    path::Path,
    process::ExitCode,
};
use view::{Load, Part};

/// How much time the graphs show, in seconds.
const GRAPHS: i64 = 120;
/// How long after the card opens the processes are read a second time, in milliseconds. Their CPU use is the
/// difference between two readings.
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
    waker: Waker,
    nvidia: Option<Nvidia>,
    gpu: Option<Gpu>,
    seen: bool,
    open: HashSet<Place>,
    /// When everything is read next. None while the pill can't be seen.
    next: Option<i64>,
    /// When the processes are read a second time, soon after the card has opened.
    soon: Option<i64>,
    sent: Sent,
}

fn main() -> ExitCode {
    run::<System>()
}

impl Program for System {
    fn start(bar: &Bar, Start { instances, surroundings, waker, .. }: Start) -> io::Result<Self> {
        bar.hello(&["get"], Vec::new())?;
        let mut pill = Self {
            words: words(&surroundings),
            surroundings,
            instances,
            entries: BTreeMap::new(),
            every: 1,
            computer: Computer::new(Path::new("/")),
            processes: Processes::default(),
            waker,
            nvidia: None,
            gpu: None,
            seen: false,
            open: HashSet::new(),
            next: None,
            soon: None,
            sent: Sent::default(),
        };
        pill.set();
        pill.read();
        Ok(pill)
    }

    fn hear(&mut self, bar: &Bar, message: ToPill) -> io::Result<()> {
        match message {
            ToPill::Settings { instances } => {
                self.sent.retain_entries(&instances);
                self.instances = instances;
                self.set();
            }
            ToPill::Surroundings { surroundings } => {
                self.words = words(&surroundings);
                self.surroundings = surroundings;
                self.set();
            }
            ToPill::Seen { seen } => {
                self.seen = seen;
                // Read once now, and then regularly.
                self.next = seen.then(now);
            }
            // The card isn't updated while it is closed, so it must be sent again before it opens.
            ToPill::Prepare { .. } => self.sent.forget(show::Part::Peek),
            ToPill::Opened { place, .. } => {
                if self.open.is_empty() {
                    self.processes.read();
                    self.computer.read_disks();
                    self.soon = Some(now() + SOON);
                    // If `nvidia-smi` isn't installed, nothing is shown from an NVIDIA GPU.
                    self.nvidia = Nvidia::start(self.every, self.waker.clone()).ok();
                }
                self.open.insert(place);
            }
            ToPill::Closed { place, .. } => {
                self.open.remove(&place);
                if self.open.is_empty() {
                    (self.processes, self.nvidia, self.gpu) = (Processes::default(), None, None);
                    self.soon = None;
                    self.sent.forget(show::Part::Peek);
                }
            }
            ToPill::Call { request, command, .. } => {
                let units = self.entries.values().next().map(|entry| entry.units).unwrap_or_default();
                bar.reply(request, command == "get", self.load(units).said())?;
            }
            _ => {}
        }
        Ok(())
    }

    fn follow(&mut self, bar: &Bar) -> io::Result<()> {
        let now = now();
        if self.next.is_some_and(|next| next <= now) {
            self.next = Some(now + self.every * 1000);
            self.read();
            if !self.open.is_empty() {
                self.computer.read_disks();
                // The processes are soon read a second time anyway. If they were read now too, there would be
                // almost no time between the readings.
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
        self.show(bar)
    }

    fn wakes(&self) -> Option<i64> {
        self.next.into_iter().chain(self.soon).min()
    }
}

impl System {
    fn set(&mut self) {
        let entry = |settings: &Settings| Entry {
            show: list_of(settings, "show").filter_map(Part::named).collect(),
            units: Units::new(&self.surroundings, settings),
        };
        self.entries =
            self.instances.iter().map(|(name, settings)| (name.clone(), entry(settings))).collect();
        self.open.retain(|place| self.instances.contains_key(&place.instance));
        // The entry with the shortest interval decides how often the computer is read.
        self.every = self.instances.values().map(|one| number(one, "interval", 1..=60)).min().unwrap_or(1);
        self.sent.forget(show::Part::Peek);
    }

    fn keeps(&self) -> usize {
        (GRAPHS / self.every).max(2) as usize
    }

    fn read(&mut self) {
        self.computer.read(self.keeps());
    }

    /// Takes the GPU's values from `nvidia-smi`, or else the load that the kernel reports.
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

    fn show(&mut self, bar: &Bar) -> io::Result<()> {
        let mut all = Vec::new();
        for (instance, entry) in &self.entries {
            let (place, load) = (Place::of(instance.clone()), self.load(entry.units));
            let mut views = vec![(show::Part::Tab, load.tab(&entry.show))];
            let is_open = self.open.iter().any(|open| open.instance == *instance);
            if is_open || !self.sent.has(&place, show::Part::Peek) {
                views.push((show::Part::Peek, load.card()));
            }
            all.push((place, views));
        }
        all.into_iter().try_for_each(|(place, views)| self.sent.show(bar, &place, views))
    }
}
