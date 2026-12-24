//! Shows the computer's load. The tab has the CPU and the memory. The card has everything else, which is only
//! read while the card is open.

mod computer;
mod gpu;
mod processes;
mod view;

use computer::Computer;
use gpu::{Gpu, Nvidia};
use ostrobar_pill::{
    Bar, Program, SentViews, Settings, Start, Texts, Units, Waker, list_setting, load_texts, now,
    number_setting, run,
};
use ostrobar_protocol::{
    message::{Place, Surroundings, ToPill},
    node::Node,
    view as show,
};
use processes::Processes;
use std::{
    collections::{BTreeMap, HashSet},
    io,
    path::Path,
    process::ExitCode,
};
use view::{Load, Part, TAB};

/// How much time the graphs show, in seconds.
const GRAPHS: i64 = 120;
/// How long after the card opens the processes are read a second time, in milliseconds. Their CPU use is the
/// difference between two readings.
const SOON: i64 = 500;
/// How long a screen reader is told the same about the tab, in milliseconds.
const STILL: i64 = 60_000;

/// What a screen reader was first told about each element, by the element's id.
type Told = BTreeMap<String, String>;

struct Entry {
    show: Vec<Part>,
    units: Units,
}

struct System {
    surroundings: Surroundings,
    words: Texts,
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
    /// What a screen reader has been told, for each entry. It would otherwise read what the keyboard is on
    /// again with every update.
    told: BTreeMap<String, Told>,
    /// When the tab is told anew, if no card is open.
    tells: i64,
    sent: SentViews,
}

fn main() -> ExitCode {
    run::<System>()
}

impl Program for System {
    fn start(bar: &Bar, Start { instances, surroundings, waker, .. }: Start) -> io::Result<Self> {
        bar.hello(&["get"], Vec::new())?;
        let mut pill = Self {
            words: load_texts(&surroundings),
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
            told: BTreeMap::new(),
            tells: 0,
            sent: SentViews::default(),
        };
        pill.set();
        pill.read();
        Ok(pill)
    }

    fn handle_message(&mut self, bar: &Bar, message: ToPill) -> io::Result<()> {
        match message {
            ToPill::Settings { instances } => {
                self.sent.retain_entries(&instances);
                self.instances = instances;
                self.set();
            }
            ToPill::Surroundings { surroundings } => {
                self.words = load_texts(&surroundings);
                self.surroundings = surroundings;
                self.set();
            }
            ToPill::Seen { seen } => {
                self.seen = seen;
                // Read once now, and then regularly.
                self.next = seen.then(now);
            }
            // The card isn't updated while it is closed, so it must be sent again before it opens.
            ToPill::Prepare { .. } => {
                self.sent.forget(show::Part::Peek);
                if self.open.is_empty() {
                    self.told.values_mut().for_each(|told| told.retain(|id, _| id == TAB));
                }
            }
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

    fn update(&mut self, bar: &Bar) -> io::Result<()> {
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
        } else if self.tells <= now {
            self.told.clear();
            self.tells = now + STILL;
        }
        self.show(bar)
    }

    fn next_wake(&self) -> Option<i64> {
        self.next.into_iter().chain(self.soon).min()
    }
}

impl System {
    fn set(&mut self) {
        let entry = |settings: &Settings| Entry {
            show: list_setting(settings, "show").filter_map(Part::named).collect(),
            units: Units::new(&self.surroundings, settings),
        };
        self.entries =
            self.instances.iter().map(|(name, settings)| (name.clone(), entry(settings))).collect();
        self.open.retain(|place| self.instances.contains_key(&place.instance));
        // The entry with the shortest interval decides how often the computer is read.
        self.every =
            self.instances.values().map(|one| number_setting(one, "interval", 1..=60)).min().unwrap_or(1);
        self.sent.forget(show::Part::Peek);
        self.told.clear();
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
        let mut told = std::mem::take(&mut self.told);
        for (instance, entry) in &self.entries {
            let (place, load) = (Place::of(instance.clone()), self.load(entry.units));
            let mut views = vec![(show::Part::Tab, load.tab(&entry.show))];
            let is_open = self.open.iter().any(|open| open.instance == *instance);
            if is_open || !self.sent.has(&place, show::Part::Peek) {
                views.push((show::Part::Peek, load.card()));
            }
            if self.surroundings.screen_reader {
                let told = told.entry(instance.clone()).or_default();
                views.iter_mut().for_each(|(_, view)| hold(&mut view.root, told));
            }
            all.push((place, views));
        }
        self.told = told;
        all.into_iter().try_for_each(|(place, views)| self.sent.show(bar, &place, views))
    }
}

/// Gives each element the words that a screen reader was first told about it. What is seen still changes.
fn hold(node: &mut Node, told: &mut Told) {
    match (&node.id, &mut node.spoken, &mut node.details) {
        // The name is what it is about, such as a process, and only the details are numbers.
        (Some(id), Some(spoken), Some(details)) => {
            let first = told.entry(format!("{id} {spoken}")).or_insert_with(|| details.clone());
            details.clone_from(first);
        }
        (Some(id), Some(spoken), None) => {
            let first = told.entry(id.clone()).or_insert_with(|| spoken.clone());
            spoken.clone_from(first);
        }
        _ => {}
    }
    node.children_mut().iter_mut().for_each(|child| hold(child, told));
}

#[cfg(test)]
mod tests {
    use super::*;
    use ostrobar_pill::parts::{column, text};
    use ostrobar_protocol::look::TextSize;

    #[test]
    fn a_screen_reader_is_told_the_same_while_the_numbers_change() {
        let mut told = Told::new();
        let mut held = |percent: &str| {
            let cpu = text(percent, TextSize::Body, "text").id("cpu").spoken(format!("CPU {percent}"));
            let mut root = column(0.0, vec![cpu]);
            hold(&mut root, &mut told);
            root.children()[0].clone()
        };
        held("5%");
        let now = held("80%");
        assert_eq!(now, text("80%", TextSize::Body, "text").id("cpu").spoken("CPU 5%"));

        let mut first = |name: &str, load: &str| {
            let mut row = text(name, TextSize::Body, "text").id("process:0").spoken(name).details(load);
            hold(&mut row, &mut told);
            [row.spoken, row.details].map(Option::unwrap_or_default)
        };
        first("editor", "5%");
        assert_eq!(first("editor", "9%"), ["editor", "5%"]);
        assert_eq!(first("game", "80%"), ["game", "80%"], "another process is never called by the old name");
    }
}
