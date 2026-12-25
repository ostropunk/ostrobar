//! Controls the volume of the output, the microphone and the apps that play sound. The wheel on the tab
//! changes the volume, and the middle button mutes it. If the bar can't be seen, a change is shown on the
//! screen instead.

mod pipewire;
mod view;

use ostrobar_pill::{
    Bar, LatestCommandRunner, Program, SentViews, Settings, Start, Texts, Waker, is_not_turned_off,
    load_texts, now, number_setting, run,
};
use ostrobar_protocol::{
    message::{ElementValue, Place, PointerButton, ToPill},
    view::Part,
};
use pipewire::{Graph, MicrophoneLevel, PipeWireWatch, Report, Sound, set_default_command};
use std::{collections::BTreeMap, io, process::ExitCode};

struct InstanceSettings {
    shows_indicator: bool,
    shows_percent: bool,
    /// How much one step of the wheel changes the volume, as a share: 0.05 is 5 %.
    step: f64,
    /// The highest volume that the wheel can set, as a share: 1.5 is 150 %.
    max_volume: f64,
}

/// What is remembered about a device to notice a change: its id, its volume in percent, and whether it is
/// muted.
type DeviceState = Option<(u32, i64, bool)>;

struct Pill {
    texts: Texts,
    settings: BTreeMap<String, InstanceSettings>,
    pipewire_watch: PipeWireWatch,
    graph: Graph,
    command_runner: LatestCommandRunner<u32>,
    waker: Waker,
    /// The places where the pill's card is open. Only then is the microphone listened to.
    open_places: Vec<Place>,
    microphone_level: Option<MicrophoneLevel>,
    /// The last known state of the output and of the microphone.
    last_states: [DeviceState; 2],
    sent_views: SentViews,
}

fn main() -> ExitCode {
    run::<Pill>()
}

impl Program for Pill {
    fn start(bar: &Bar, Start { instances, surroundings, waker, .. }: Start) -> io::Result<Self> {
        bar.send_hello(&[], Vec::new())?;
        Ok(Self {
            texts: load_texts(&surroundings),
            settings: read_settings(&instances),
            pipewire_watch: PipeWireWatch::start(waker.clone()),
            graph: Graph::default(),
            command_runner: LatestCommandRunner::start(),
            waker,
            open_places: Vec::new(),
            microphone_level: None,
            last_states: [None; 2],
            sent_views: SentViews::default(),
        })
    }

    fn handle_message(&mut self, _: &Bar, message: ToPill) -> io::Result<()> {
        match message {
            ToPill::Settings { instances } => {
                self.settings = read_settings(&instances);
                self.sent_views.retain_instances(&instances);
                self.open_places.retain(|place| instances.contains_key(&place.instance));
            }
            ToPill::Surroundings { surroundings } => self.texts = load_texts(&surroundings),
            ToPill::Opened { place, .. } if !self.open_places.contains(&place) => {
                self.open_places.push(place)
            }
            ToPill::Closed { place, .. } => self.open_places.retain(|open_place| *open_place != place),
            ToPill::Click { button: PointerButton::Middle, .. } => {
                self.change_sound(self.graph.default_output().map(|output| output.id), |output| {
                    output.is_muted = !output.is_muted
                });
            }
            ToPill::Action { place, action, value } => self.handle_action(&place, &action, value),
            _ => {}
        }
        Ok(())
    }

    fn update(&mut self, bar: &Bar) -> io::Result<()> {
        self.graph.drop_expired_changes(now());
        while let Some(report) = self.pipewire_watch.take_report() {
            match report {
                Report::Restarted => self.graph = Graph::default(),
                Report::Objects(objects) => self.graph.apply_objects(objects),
            }
        }
        self.show_volume_changes(bar)?;
        self.measure_microphone();
        self.send_views(bar)
    }

    fn next_wake(&self) -> Option<i64> {
        self.graph.next_deadline()
    }
}

fn read_settings(instances: &BTreeMap<String, Settings>) -> BTreeMap<String, InstanceSettings> {
    let read_instance = |settings| InstanceSettings {
        shows_indicator: is_not_turned_off(settings, "showChanges"),
        shows_percent: is_not_turned_off(settings, "level"),
        step: number_setting(settings, "step", 1..=25) as f64 / 100.0,
        max_volume: number_setting(settings, "maxVolume", 100..=150) as f64 / 100.0,
    };
    instances.iter().map(|(name, settings)| (name.clone(), read_instance(settings))).collect()
}

impl Pill {
    fn handle_action(&mut self, place: &Place, action: &str, value: Option<ElementValue>) {
        let Some(&InstanceSettings { step, max_volume, .. }) = self.settings.get(&place.instance) else {
            return;
        };
        let number = if let Some(ElementValue::Number(number)) = value { number } else { 0.0 };
        let change_by_steps = |sound: &mut Sound| {
            sound.is_muted = false;
            sound.set_volume((sound.volume() + number * step).clamp(0.0, max_volume));
        };
        if action == "step" {
            return self.change_sound(self.graph.default_output().map(|output| output.id), change_by_steps);
        }
        let Some((action, Ok(id))) = action.split_once(':').map(|(action, id)| (action, id.parse())) else {
            return;
        };
        match action {
            "step" => self.change_sound(Some(id), change_by_steps),
            "volume" => self.change_sound(Some(id), |sound| {
                sound.is_muted = false;
                sound.set_volume((number / 100.0).clamp(0.0, 1.0));
            }),
            "mute" => self.change_sound(Some(id), |sound| sound.is_muted = !sound.is_muted),
            "choose" => self.command_runner.run(id, set_default_command(id)),
            _ => {}
        }
    }

    fn change_sound(&mut self, id: Option<u32>, change: impl FnOnce(&mut Sound)) {
        let Some(mut sound) = id.and_then(|id| self.graph.get(id)).cloned() else { return };
        change(&mut sound);
        self.command_runner.run(sound.id, self.graph.note_change_and_make_command(sound, now()));
    }

    /// Shows a changed volume on the screen, for when the bar can't be seen.
    fn show_volume_changes(&mut self, bar: &Bar) -> io::Result<()> {
        for (last_state, sound) in
            self.last_states.iter_mut().zip([self.graph.default_output(), self.graph.default_input()])
        {
            let state = sound.map(|s| (s.id, (s.volume() * 100.0).round() as i64, s.is_muted));
            let before = std::mem::replace(last_state, state);
            // If there is another device now, or the first one, its volume hasn't changed.
            let has_changed =
                before.zip(state).is_some_and(|(before, state)| before.0 == state.0 && before != state);
            if let Some(sound) = sound
                .filter(|_| has_changed && self.settings.values().any(|settings| settings.shows_indicator))
            {
                bar.send(&view::indicator(&self.texts, sound))?;
            }
        }
        Ok(())
    }

    /// Measures how loud the microphone is, but only while a card shows it.
    fn measure_microphone(&mut self) {
        let is_needed =
            !self.open_places.is_empty() && self.graph.default_input().is_some_and(|input| !input.is_muted);
        if !is_needed {
            self.microphone_level = None;
        } else if self.microphone_level.is_none() {
            self.microphone_level = MicrophoneLevel::start(self.waker.clone())
                .inspect_err(|e| eprintln!("the microphone's level: pw-record: {e}"))
                .ok();
        }
    }

    fn send_views(&mut self, bar: &Bar) -> io::Result<()> {
        let level = self.microphone_level.as_ref().map_or(0.0, MicrophoneLevel::current);
        // This level changes many times a second, so it is sent by itself. Usually nothing else has changed.
        self.sent_views.update_node(bar, Part::Peek, &view::level_meter(level))?;
        for (instance, settings) in &self.settings {
            let tab = view::tab(&self.graph, &self.texts, settings.shows_percent);
            let card = view::card(&self.graph, &self.texts, level);
            self.sent_views.show(
                bar,
                &Place::for_instance(instance.clone()),
                [(Part::Tab, tab), (Part::Peek, card)],
            )?;
        }
        Ok(())
    }
}
