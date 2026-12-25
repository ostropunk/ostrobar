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
    view as protocol_view,
};
use processes::Processes;
use std::{
    collections::{BTreeMap, HashSet},
    io,
    path::Path,
    process::ExitCode,
};
use view::{TAB_ID, TabPart, ViewData};

/// How much time the graphs show, in seconds.
const GRAPH_SECONDS: i64 = 120;
/// How long after the card opens the processes are read a second time, in milliseconds. Their CPU use is the
/// difference between two readings.
const SECOND_READING_DELAY_MS: i64 = 500;
/// How long a screen reader is told the same about the tab, in milliseconds.
const SPOKEN_TEXT_LIFETIME_MS: i64 = 60_000;

/// What a screen reader was first told about each element, by the element's id.
type SpokenTexts = BTreeMap<String, String>;

struct InstanceSettings {
    shown_parts: Vec<TabPart>,
    units: Units,
}

struct System {
    surroundings: Surroundings,
    texts: Texts,
    instances: BTreeMap<String, Settings>,
    settings: BTreeMap<String, InstanceSettings>,
    /// Seconds between readings.
    read_interval_seconds: i64,
    computer: Computer,
    processes: Processes,
    waker: Waker,
    nvidia: Option<Nvidia>,
    gpu: Option<Gpu>,
    is_visible: bool,
    open_places: HashSet<Place>,
    /// When everything is read next. None while the pill can't be seen.
    next_read_at: Option<i64>,
    /// When the processes are read a second time, soon after the card has opened.
    second_read_at: Option<i64>,
    /// What a screen reader has been told, for each entry. It would otherwise read what the keyboard is on
    /// again with every update.
    spoken_texts: BTreeMap<String, SpokenTexts>,
    /// When the tab is told anew, if no card is open.
    spoken_reset_at: i64,
    sent_views: SentViews,
}

fn main() -> ExitCode {
    run::<System>()
}

impl Program for System {
    fn start(bar: &Bar, Start { instances, surroundings, waker, .. }: Start) -> io::Result<Self> {
        bar.send_hello(&["get"], Vec::new())?;
        let mut pill = Self {
            texts: load_texts(&surroundings),
            surroundings,
            instances,
            settings: BTreeMap::new(),
            read_interval_seconds: 1,
            computer: Computer::new(Path::new("/")),
            processes: Processes::default(),
            waker,
            nvidia: None,
            gpu: None,
            is_visible: false,
            open_places: HashSet::new(),
            next_read_at: None,
            second_read_at: None,
            spoken_texts: BTreeMap::new(),
            spoken_reset_at: 0,
            sent_views: SentViews::default(),
        };
        pill.apply_settings();
        pill.read_computer();
        Ok(pill)
    }

    fn handle_message(&mut self, bar: &Bar, message: ToPill) -> io::Result<()> {
        match message {
            ToPill::Settings { instances } => {
                self.sent_views.retain_instances(&instances);
                self.instances = instances;
                self.apply_settings();
            }
            ToPill::Surroundings { surroundings } => {
                self.texts = load_texts(&surroundings);
                self.surroundings = surroundings;
                self.apply_settings();
            }
            ToPill::Visible { visible, .. } => {
                self.is_visible = visible;
                // Read once now, and then regularly.
                self.next_read_at = visible.then(now);
            }
            // The card isn't updated while it is closed, so it must be sent again before it opens.
            ToPill::Prepare { .. } => {
                self.sent_views.forget_part(protocol_view::Part::Peek);
                if self.open_places.is_empty() {
                    self.spoken_texts
                        .values_mut()
                        .for_each(|spoken_texts| spoken_texts.retain(|id, _| id == TAB_ID));
                }
            }
            ToPill::Opened { place, .. } => {
                if self.open_places.is_empty() {
                    self.processes.read();
                    self.computer.read_disk_temperatures();
                    self.second_read_at = Some(now() + SECOND_READING_DELAY_MS);
                    // If `nvidia-smi` isn't installed, nothing is shown from an NVIDIA GPU.
                    self.nvidia = Nvidia::start(self.read_interval_seconds, self.waker.clone()).ok();
                }
                self.open_places.insert(place);
            }
            ToPill::Closed { place, .. } => {
                self.open_places.remove(&place);
                if self.open_places.is_empty() {
                    (self.processes, self.nvidia, self.gpu) = (Processes::default(), None, None);
                    self.second_read_at = None;
                    self.sent_views.forget_part(protocol_view::Part::Peek);
                }
            }
            ToPill::Call { request, command, .. } => {
                let units = self.settings.values().next().map(|settings| settings.units).unwrap_or_default();
                bar.reply(request, command == "get", self.view_data(units).status_text())?;
            }
            _ => {}
        }
        Ok(())
    }

    fn update(&mut self, bar: &Bar) -> io::Result<()> {
        let now = now();
        if self.next_read_at.is_some_and(|read_at| read_at <= now) {
            self.next_read_at = Some(now + self.read_interval_seconds * 1000);
            self.read_computer();
            if !self.open_places.is_empty() {
                self.computer.read_disk_temperatures();
                // The processes are soon read a second time anyway. If they were read now too, there would be
                // almost no time between the readings.
                if self.second_read_at.is_none() {
                    self.processes.read();
                }
            }
        }
        if self.second_read_at.is_some_and(|read_at| read_at <= now) {
            self.second_read_at = None;
            self.processes.read();
        }
        if !self.open_places.is_empty() {
            self.find_gpu();
        } else if self.spoken_reset_at <= now {
            self.spoken_texts.clear();
            self.spoken_reset_at = now + SPOKEN_TEXT_LIFETIME_MS;
        }
        self.send_views(bar)
    }

    fn next_wake(&self) -> Option<i64> {
        self.next_read_at.into_iter().chain(self.second_read_at).min()
    }
}

impl System {
    fn apply_settings(&mut self) {
        let read_instance = |settings: &Settings| InstanceSettings {
            shown_parts: list_setting(settings, "show").filter_map(TabPart::from_name).collect(),
            units: Units::new(&self.surroundings, settings),
        };
        self.settings =
            self.instances.iter().map(|(name, settings)| (name.clone(), read_instance(settings))).collect();
        self.open_places.retain(|place| self.instances.contains_key(&place.instance));
        // The entry with the shortest interval decides how often the computer is read.
        self.read_interval_seconds = self
            .instances
            .values()
            .map(|settings| number_setting(settings, "updateEverySeconds", 1..=60))
            .min()
            .unwrap_or(1);
        self.sent_views.forget_part(protocol_view::Part::Peek);
        self.spoken_texts.clear();
    }

    fn max_readings(&self) -> usize {
        (GRAPH_SECONDS / self.read_interval_seconds).max(2) as usize
    }

    fn read_computer(&mut self) {
        self.computer.read(self.max_readings());
    }

    /// Takes the GPU's values from `nvidia-smi`, or else the load that the kernel reports.
    fn find_gpu(&mut self) {
        let kernel_gpu =
            || Some(Gpu { name: "GPU".into(), load: Some(self.computer.gpu_load()?), ..Gpu::default() });
        self.gpu = self.nvidia.as_ref().and_then(Nvidia::latest_gpu).or_else(kernel_gpu);
    }

    fn view_data(&self, units: Units) -> ViewData<'_> {
        ViewData {
            texts: &self.texts,
            units,
            computer: &self.computer,
            processes: &self.processes,
            gpu: self.gpu.as_ref(),
            max_readings: self.max_readings(),
        }
    }

    fn send_views(&mut self, bar: &Bar) -> io::Result<()> {
        let mut views_by_place = Vec::new();
        let mut spoken_texts = std::mem::take(&mut self.spoken_texts);
        for (instance, settings) in &self.settings {
            let (place, view_data) = (Place::for_instance(instance.clone()), self.view_data(settings.units));
            let mut views = vec![(protocol_view::Part::Tab, view_data.tab(&settings.shown_parts))];
            let is_open = self.open_places.iter().any(|place| place.instance == *instance);
            if is_open || !self.sent_views.has(&place, protocol_view::Part::Peek) {
                views.push((protocol_view::Part::Peek, view_data.card()));
            }
            if self.surroundings.screen_reader {
                let instance_texts = spoken_texts.entry(instance.clone()).or_default();
                views.iter_mut().for_each(|(_, view)| keep_spoken_texts(&mut view.root, instance_texts));
            }
            views_by_place.push((place, views));
        }
        self.spoken_texts = spoken_texts;
        views_by_place.into_iter().try_for_each(|(place, views)| self.sent_views.show(bar, &place, views))
    }
}

/// Gives each element the words that a screen reader was first told about it. What is seen still changes.
fn keep_spoken_texts(node: &mut Node, spoken_texts: &mut SpokenTexts) {
    match (&node.id, &mut node.spoken, &mut node.spoken_details) {
        // The name is what it is about, such as a process, and only the details are numbers.
        (Some(id), Some(spoken), Some(details)) => {
            let first_text = spoken_texts.entry(format!("{id} {spoken}")).or_insert_with(|| details.clone());
            details.clone_from(first_text);
        }
        (Some(id), Some(spoken), None) => {
            let first_text = spoken_texts.entry(id.clone()).or_insert_with(|| spoken.clone());
            spoken.clone_from(first_text);
        }
        _ => {}
    }
    node.children_mut().iter_mut().for_each(|child| keep_spoken_texts(child, spoken_texts));
}

#[cfg(test)]
mod tests {
    use super::*;
    use ostrobar_pill::elements::{column, text};
    use ostrobar_protocol::look::TextSize;

    #[test]
    fn a_screen_reader_is_told_the_same_while_the_numbers_change() {
        let mut spoken_texts = SpokenTexts::new();
        let mut spoken_node = |percent: &str| {
            let cpu = text(percent, TextSize::Body, "text").id("cpu").spoken(format!("CPU {percent}"));
            let mut root = column(0.0, vec![cpu]);
            keep_spoken_texts(&mut root, &mut spoken_texts);
            root.children()[0].clone()
        };
        spoken_node("5%");
        let cpu_node = spoken_node("80%");
        assert_eq!(cpu_node, text("80%", TextSize::Body, "text").id("cpu").spoken("CPU 5%"));

        let mut spoken_row = |name: &str, load: &str| {
            let mut row =
                text(name, TextSize::Body, "text").id("process:0").spoken(name).spoken_details(load);
            keep_spoken_texts(&mut row, &mut spoken_texts);
            [row.spoken, row.spoken_details].map(Option::unwrap_or_default)
        };
        spoken_row("editor", "5%");
        assert_eq!(spoken_row("editor", "9%"), ["editor", "5%"]);
        assert_eq!(
            spoken_row("game", "80%"),
            ["game", "80%"],
            "another process is never called by the old name"
        );
    }
}
