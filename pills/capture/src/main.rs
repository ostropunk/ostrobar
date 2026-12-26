//! Takes screenshots, makes recordings, saves the last seconds of the screen, and streams live.

mod recorder;
mod screen_share;
mod screenshot;
#[cfg(test)]
mod stand_ins;
mod view;

use ostrobar_pill::{
    Bar, Hello, Program, SentViews, Settings, Start, Texts, Work, captures::CaptureSummary, compositor, file,
    first_settings, keyring, launch, load_texts, notification, now, number_setting, run, text_setting,
    time_for_file_name,
};
use ostrobar_protocol::{
    message::{ElementValue, FromPill, Parcel, Place, Receiver, ToPill},
    view::Part,
};
use recorder::{ALL_KINDS, PreparedRecording, RecorderKind, RunningRecorder, Sound, Source, StopRequests};
use screen_share::ScreenShareWatch;
use screenshot::ScreenshotTarget;
use serde::{Deserialize, Serialize};
use serde_json::{Value as Json, json};
use std::{
    collections::{BTreeMap, HashSet},
    io,
    path::{Path, PathBuf},
    process::ExitCode,
    thread,
    time::Duration,
};
use view::{SERVICES, Service, ViewData};

const COMMANDS: [&str; 11] = [
    "toggle",
    "screenshot",
    "record",
    "stopRecording",
    "replay",
    "setReplay",
    "replayState",
    "saveReplay",
    "stream",
    "setStream",
    "streamState",
];
/// How often the pill checks that the recorders are still running, in milliseconds. A recorder may end by
/// itself.
const CHECK_INTERVAL_MS: i64 = 2_000;
const SECOND_MS: i64 = 1_000;
/// How long it takes for a card, or the last number of the countdown, to disappear from the screen.
const DISAPPEAR_TIME: Duration = Duration::from_millis(300);
/// The names under which the stream's address is kept in the keyring. The address includes the stream key, so
/// it is kept nowhere else.
const ADDRESS_SECRET: (&str, &str) = ("ostrobar-stream", "default");
/// How long the user has to unlock the keyring, in seconds.
const UNLOCK_TIME_LIMIT_SECONDS: u32 = 120;

/// The user's choices in the card, which are kept for the next time.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Choices {
    /// Record the whole screen. If false, the user draws an area.
    screen: bool,
    sound: Sound,
}

/// The result of work that was done on another thread.
enum WorkResult {
    ScreenshotTaken(Result<Option<PathBuf>, String>),
    /// The user has picked what to record, or has cancelled.
    RecordingPrepared(Result<Option<PreparedRecording>, String>),
    RecorderChanged(RecorderKind, Result<Option<RunningRecorder>, String>),
    RecordingStopped(Result<PathBuf, String>),
    /// Which of the recorders are still running.
    RecordersChecked(Vec<(RecorderKind, bool)>),
    /// Whether the stream has an address. It is None if the keyring is locked, because then it isn't known.
    AddressChecked(Option<bool>),
    /// The same after the user has changed the address, and a message to show about it.
    AddressSaved(Option<bool>, Option<&'static str>),
}

/// The countdown before a recording.
struct Countdown {
    seconds_left: i64,
    next_at: i64,
    recording: PreparedRecording,
}

/// What is being done with a recorder that is being started or stopped.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BusyStep {
    /// This is also while the user picks what to capture, and during the countdown.
    Starting,
    Stopping,
}

struct Pill {
    texts: Texts,
    instances: BTreeMap<String, Settings>,
    folder: PathBuf,
    choices: Choices,
    work: Work<WorkResult>,
    screen_share: ScreenShareWatch,
    recorders: BTreeMap<RecorderKind, RunningRecorder>,
    /// The recorders that are being started or stopped. Nothing else is done with them until that has
    /// finished.
    busy_steps: BTreeMap<RecorderKind, BusyStep>,
    /// The recorders that the user has stopped before they had started. They are stopped as soon as they can be.
    stop_requests: StopRequests,
    is_checking: bool,
    next_check_at: i64,
    countdown: Option<Countdown>,
    /// The file of the last screenshot.
    last_screenshot: Option<PathBuf>,
    is_visible: bool,
    open_places: HashSet<Place>,
    receivers: Vec<Receiver>,
    last_request: u64,
    /// The name of the receiver that the last picture was sent to.
    last_receiver: String,
    /// What captures show. None until the bar has told.
    captures: Option<CaptureSummary>,
    can_stream: bool,
    asked_service: Option<Service>,
    stream_message_key: Option<&'static str>,
    sent_views: SentViews,
}

fn main() -> ExitCode {
    run::<Pill>()
}

impl Program for Pill {
    fn start(bar: &Bar, start: Start) -> io::Result<Self> {
        let mut pill = Self::new(start);
        bar.send_hello_with(Hello { commands: &COMMANDS, manages_bar: true, ..Hello::default() })?;
        pill.request_captures(bar)?;
        pill.check_address();
        Ok(pill)
    }

    fn handle_message(&mut self, bar: &Bar, message: ToPill) -> io::Result<()> {
        match message {
            ToPill::Settings { instances } => {
                self.sent_views.retain_instances(&instances);
                self.instances = instances;
            }
            ToPill::Surroundings { surroundings } => self.texts = load_texts(&surroundings),
            ToPill::BarChanged => self.request_captures(bar)?,
            ToPill::Visible { visible, .. } => self.is_visible = visible,
            ToPill::Managed { result: Ok(answer), .. } if answer["captures"].is_object() => {
                self.captures = CaptureSummary::deserialize(&answer["captures"])
                    .inspect_err(|e| eprintln!("what captures show: {e}"))
                    .ok();
            }
            ToPill::Managed { result: Err(e), .. } => eprintln!("the bar: {e}"),
            ToPill::Opened { place, .. } => {
                if self.open_places.is_empty() {
                    self.check_address();
                }
                self.open_places.insert(place);
                self.request_receivers(bar)?;
            }
            ToPill::Closed { place, .. } => {
                self.open_places.remove(&place);
                if self.open_places.is_empty() {
                    (self.asked_service, self.stream_message_key) = (None, None);
                }
            }
            ToPill::Receivers { receivers, .. } => self.receivers = receivers,
            ToPill::Sent { id: Some(_), .. } => {
                self.close_card(bar)?;
            }
            ToPill::Sent { id: None, .. } => self.notify_not_sent(&self.last_receiver),
            ToPill::Action { place, action, value } => {
                // The bar changes a chip by itself when it is pressed. Send the card again to show the real
                // state.
                self.sent_views.forget_part(Part::Peek);
                self.handle_action(bar, &place, &action, value)?;
            }
            ToPill::Call { request, command, args } => {
                let (ok, answer) = self.run_command(bar, &command, args.first().map(String::as_str))?;
                bar.reply(request, ok, answer)?;
            }
            ToPill::ForgetUser => {
                self.last_screenshot = None;
                file::save(&self.folder.join("last-screenshot.json"), &self.last_screenshot);
            }
            _ => {}
        }
        Ok(())
    }

    fn update(&mut self, bar: &Bar) -> io::Result<()> {
        while let Some(result) = self.work.take_result() {
            self.handle_result(bar, result)?;
        }
        let now = now();
        if self.countdown.as_ref().is_some_and(|countdown| countdown.next_at <= now) {
            self.advance_countdown(bar)?;
        }
        if !self.recorders.is_empty() && !self.is_checking && self.next_check_at <= now {
            self.is_checking = true;
            let kinds: Vec<_> = self.recorders.keys().copied().collect();
            self.work.start(move || {
                WorkResult::RecordersChecked(
                    kinds.into_iter().map(|kind| (kind, kind.is_running())).collect(),
                )
            });
        }
        self.send_views(bar)
    }

    fn next_wake(&self) -> Option<i64> {
        let next_second = next_shown_second(self.recorders.keys(), self.is_visible, now());
        let next_check = (!self.recorders.is_empty() && !self.is_checking).then_some(self.next_check_at);
        let next_count = self.countdown.as_ref().map(|countdown| countdown.next_at);
        [next_second, next_check, next_count].into_iter().flatten().min()
    }
}

impl Pill {
    fn new(Start { instances, surroundings, state_folder: folder, waker }: Start) -> Self {
        Self {
            texts: load_texts(&surroundings),
            instances,
            choices: file::read(&folder.join("choices.json")),
            work: Work::new(waker.clone()),
            screen_share: ScreenShareWatch::start(waker),
            recorders: ALL_KINDS.iter().filter_map(|kind| Some((*kind, kind.find_recorder()?))).collect(),
            busy_steps: BTreeMap::new(),
            stop_requests: StopRequests::default(),
            is_checking: false,
            next_check_at: 0,
            countdown: None,
            last_screenshot: file::read(&folder.join("last-screenshot.json")),
            is_visible: true,
            folder,
            open_places: HashSet::new(),
            receivers: Vec::new(),
            last_request: 0,
            last_receiver: String::new(),
            captures: None,
            can_stream: false,
            asked_service: None,
            stream_message_key: None,
            sent_views: SentViews::default(),
        }
    }

    /// Tells the user that a receiver didn't accept what was sent to it.
    fn notify_not_sent(&self, receiver: &str) {
        let title = self.texts.t("it_wasn_t_sent", &[("receiver", receiver.into())]);
        notification::show("dialog-warning", false, &title, "");
    }

    fn t(&self, key: &str) -> String {
        self.texts.t(key, &[])
    }

    /// The settings of the first entry. They decide what all the entries share.
    fn settings(&self) -> &Settings {
        first_settings(&self.instances)
    }

    fn handle_action(
        &mut self,
        bar: &Bar,
        place: &Place,
        action: &str,
        value: Option<ElementValue>,
    ) -> io::Result<()> {
        let (name, argument) = action.split_once(':').unwrap_or((action, ""));
        let is_on = value == Some(ElementValue::Bool(true));
        match name {
            "screenshot" => {
                if let Some(target) = ScreenshotTarget::from_name(argument) {
                    self.take_screenshot(bar, target)?;
                }
            }
            "target" => self.save_choices(Choices { screen: argument == "screen", ..self.choices }),
            "record" => self.toggle_recording(bar)?,
            "stopRecording" => self.stop_recording(bar)?,
            "sound" => {
                let sound = serde_json::from_value(argument.into()).unwrap_or_default();
                self.save_choices(Choices { sound, ..self.choices });
            }
            "countdownSeconds" => {
                let value = argument.parse::<i64>().ok().map_or(Json::Null, Json::from);
                let (instance, setting) = (place.instance.clone(), "countdownSeconds".into());
                bar.send(&FromPill::Set { instance, setting, value })?;
            }
            "replay" => self.set_replay(!self.is_on_or_starting(RecorderKind::Replay)),
            "saveReplay" => {
                self.close_card(bar)?;
                self.save_replay();
            }
            "stream" => self.set_stream(!self.is_on_or_starting(RecorderKind::Stream)),
            "setUp" => {
                (self.asked_service, self.stream_message_key) = (Some(Service::Twitch), None);
                self.send_views(bar)?;
                bar.open_card(place.clone(), Part::Full)?;
            }
            "service" => self.asked_service = SERVICES.into_iter().find(|service| service.name() == argument),
            "address" => {
                if let (Some(ElementValue::Secret { secret }), Some(service)) = (value, self.asked_service) {
                    self.save_address(service, secret.trim());
                }
            }
            "cancel" => (self.asked_service, self.stream_message_key) = (None, None),
            "withoutBar" => {
                self.change_captures(bar, "bar", |captures| captures.turn_switch("bar", is_on))?
            }
            "withoutPopups" => {
                self.change_captures(bar, "popups", |captures| captures.turn_switch("popups", is_on))?
            }
            "onlyChosenApps" => {
                self.change_captures(bar, "onlyChosenApps", |captures| captures.set_only_chosen_apps(is_on))?
            }
            "chosenApp" => {
                let choose = |captures: &mut CaptureSummary| Some(captures.choose_app(argument, is_on));
                self.change_captures(bar, "chosenApps", choose)?
            }
            "last" => {
                if let Some(screenshot) = &self.last_screenshot {
                    launch(&["xdg-open", &screenshot.to_string_lossy()]);
                }
                self.close_card(bar)?;
            }
            "send" => {
                if let Some(screenshot) = &self.last_screenshot {
                    let receiver = self.receivers.iter().find(|receiver| receiver.id == argument);
                    self.last_receiver = receiver.map(|receiver| receiver.label.clone()).unwrap_or_default();
                    self.last_request += 1;
                    let (data, label) = (screenshot.to_string_lossy().into(), file_name(screenshot));
                    let parcel = Parcel { kind: "picture".into(), data, label, key: None };
                    bar.send(&FromPill::Send { request: self.last_request, to: argument.into(), parcel })?;
                }
            }
            _ => {}
        }
        Ok(())
    }

    /// Runs a command. Returns whether it was valid, and the answer to it.
    fn run_command(
        &mut self,
        bar: &Bar,
        command: &str,
        argument: Option<&str>,
    ) -> io::Result<(bool, String)> {
        let kind = if command.to_lowercase().contains("stream") {
            RecorderKind::Stream
        } else {
            RecorderKind::Replay
        };
        let is_on = self.is_on_or_starting(kind);
        let wants_on = match command {
            "toggle" => {
                bar.toggle_card(self.open_places.iter().next(), self.instances.keys().next())?;
                return Ok((true, String::new()));
            }
            "screenshot" => {
                let Some(target) = argument.and_then(ScreenshotTarget::from_name) else {
                    return Ok((false, "screenshot area|window|screen".into()));
                };
                self.take_screenshot(bar, target)?;
                return Ok((true, String::new()));
            }
            "record" | "stopRecording" => {
                if command == "record" {
                    self.toggle_recording(bar)?
                } else {
                    self.stop_recording(bar)?
                }
                return Ok((true, String::new()));
            }
            "saveReplay" => {
                self.save_replay();
                return Ok((true, String::new()));
            }
            "replay" | "stream" => !is_on,
            "setReplay" | "setStream" => match argument {
                Some("true" | "on") => true,
                Some("false" | "off") => false,
                _ => return Ok((false, format!("{command} true|false"))),
            },
            _ => is_on,
        };
        if wants_on != is_on {
            if kind == RecorderKind::Stream { self.set_stream(wants_on) } else { self.set_replay(wants_on) }
        }
        Ok((true, if wants_on { "on" } else { "off" }.into()))
    }

    // ── the bar's own settings: what captures leave out ──

    fn send_manage_request(&mut self, bar: &Bar, command: &str, data: Json) -> io::Result<()> {
        self.last_request += 1;
        bar.send(&FromPill::Manage { request: self.last_request, command: command.into(), data })
    }

    fn request_captures(&mut self, bar: &Bar) -> io::Result<()> {
        self.send_manage_request(bar, "get", json!(["captures"]))
    }

    /// Changes one of the settings in "captures". `change` returns its new value, or None if nothing should be changed.
    fn change_captures(
        &mut self,
        bar: &Bar,
        member: &str,
        change: impl FnOnce(&mut CaptureSummary) -> Option<Json>,
    ) -> io::Result<()> {
        let Some(value) = self.captures.as_mut().and_then(change) else { return Ok(()) };
        self.send_manage_request(bar, "set", json!({ "key": "captures", "member": member, "value": value }))
    }

    fn request_receivers(&mut self, bar: &Bar) -> io::Result<()> {
        self.last_request += 1;
        bar.send(&FromPill::Receivers { request: self.last_request, kind: "picture".into() })
    }

    /// Whether something is hidden in captures. As long as the bar hasn't told, something may be. Another program can also
    /// have something on the screen that is never shown to others.
    fn may_hide_something(&self) -> bool {
        let has_private_layer =
            || compositor::current().is_some_and(|c| c.has_private_layer().unwrap_or(true));
        self.captures.as_ref().is_none_or(|captures| captures.leaves_something_out) || has_private_layer()
    }

    /// Returns what to capture when the whole screen is wanted. If something, such as the bar or the lens, must
    /// be left out, it has to go through the screen picker. A direct capture of the screen always includes
    /// them, whatever the compositor is told.
    fn screen_source(&self) -> Option<Source> {
        let compositor = compositor::current();
        let lens = compositor.as_ref().and_then(|c| c.lens().ok()?);
        let hides_lens = lens.is_some_and(|lens| lens.on && !lens.in_captures);
        if self.may_hide_something() || hides_lens {
            return Some(Source::Portal);
        }
        compositor.and_then(|c| c.focused_screen()).map(Source::Screen)
    }

    /// Returns what a recorder should capture of the whole screen. If that isn't known, the user is told.
    fn screen_source_or_notify(&self, kind: RecorderKind) -> Option<Source> {
        let source = self.screen_source();
        if source.is_none() {
            self.notify_failure(failure_key(kind), screenshot::NO_SCREEN);
        }
        source
    }

    // ── doing things ──

    /// Closes the card, so that it isn't part of the capture. Returns whether it was open.
    fn close_card(&mut self, bar: &Bar) -> io::Result<bool> {
        let was_open = !self.open_places.is_empty();
        for place in &self.open_places {
            bar.close_card(place)?;
        }
        Ok(was_open)
    }

    fn save_choices(&mut self, choices: Choices) {
        self.choices = choices;
        file::save(&self.folder.join("choices.json"), &choices);
    }

    /// Returns the folder where captures are saved. If nothing can be saved there, it notifies the user and
    /// returns None.
    fn capture_folder_or_notify(
        &self,
        setting: &str,
        folder_name: &str,
        subfolder: &str,
        failure_key: &str,
    ) -> Option<PathBuf> {
        let folder =
            screenshot::capture_folder(text_setting(self.settings(), setting), folder_name, subfolder);
        folder
            .map_err(|folder| {
                let text = unusable_folder_text(&self.texts, &folder, setting);
                notification::show("dialog-error", true, &self.t(failure_key), &text);
            })
            .ok()
    }

    fn video_folder(&self, failure_key: &str) -> Option<PathBuf> {
        self.capture_folder_or_notify("videoFolder", "VIDEOS", "", failure_key)
    }

    fn take_screenshot(&mut self, bar: &Bar, target: ScreenshotTarget) -> io::Result<()> {
        let subfolder = self.t("screenshots");
        let Some(folder) =
            self.capture_folder_or_notify("shotFolder", "PICTURES", &subfolder, "the_screenshot_failed")
        else {
            return Ok(());
        };
        let file = screenshot::unused_file(&folder, &time_for_file_name(now()), "png");
        let delay = if self.close_card(bar)? { DISAPPEAR_TIME } else { Duration::ZERO };
        self.work.start(move || {
            thread::sleep(delay);
            WorkResult::ScreenshotTaken(
                screenshot::take_screenshot(target, &file).map(|is_taken| is_taken.then_some(file)),
            )
        });
        Ok(())
    }

    /// Starts a recording with the same choices as the last one. If one is already running or about to start,
    /// it is stopped.
    fn toggle_recording(&mut self, bar: &Bar) -> io::Result<()> {
        let kind = RecorderKind::Recording;
        if self.recorders.contains_key(&kind) || self.busy_steps.contains_key(&kind) {
            return self.stop_recording(bar);
        }
        // A recording of an area reads the screen directly, and would show what is hidden.
        let is_whole_screen = self.choices.screen || self.may_hide_something();
        let source = if is_whole_screen { self.screen_source_or_notify(kind) } else { Some(Source::Area) };
        let (Some(source), Some(folder)) = (source, self.video_folder("the_recording_failed")) else {
            return Ok(());
        };
        let file = screenshot::unused_file(&folder, &time_for_file_name(now()), "mp4");
        let (sound, delay) =
            (self.choices.sound, if self.close_card(bar)? { DISAPPEAR_TIME } else { Duration::ZERO });
        self.busy_steps.insert(kind, BusyStep::Starting);
        self.stop_requests.set(kind, false);
        let stop_requests = self.stop_requests.clone();
        self.work.start(move || {
            thread::sleep(delay);
            WorkResult::RecordingPrepared(recorder::prepare_recording(&source, sound, file, &stop_requests))
        });
        Ok(())
    }

    fn stop_recording(&mut self, bar: &Bar) -> io::Result<()> {
        let kind = RecorderKind::Recording;
        if let Some(countdown) = self.countdown.take() {
            countdown.recording.cancel();
            self.busy_steps.remove(&kind);
            let spoken = self.t("count_in_cancelled");
            bar.send(&FromPill::Large { text: String::new(), spoken })?;
        } else if let Some(recorder) = self.recorders.remove(&kind) {
            self.finish_recording(recorder);
        } else {
            self.stop_requests.set(kind, true);
        }
        Ok(())
    }

    fn finish_recording(&mut self, recorder: RunningRecorder) {
        self.busy_steps.insert(RecorderKind::Recording, BusyStep::Stopping);
        self.work.start(move || WorkResult::RecordingStopped(recorder::stop_recording(&recorder)));
    }

    fn set_replay(&mut self, is_on: bool) {
        let seconds = number_setting(self.settings(), "replaySeconds", 5..=3_600);
        self.set_recorder(RecorderKind::Replay, is_on, |pill| {
            let (source, sound) = (pill.screen_source_or_notify(RecorderKind::Replay)?, pill.choices.sound);
            let folder = pill.video_folder("replays_couldn_t_start")?;
            let stop_requests = pill.stop_requests.clone();
            Some(Box::new(move || recorder::start_replay(&source, sound, &folder, seconds, &stop_requests)))
        });
    }

    fn set_stream(&mut self, is_on: bool) {
        let bitrate = number_setting(self.settings(), "streamBitrate", 100..=100_000);
        self.set_recorder(RecorderKind::Stream, is_on, |pill| {
            let (source, sound) = (pill.screen_source_or_notify(RecorderKind::Stream)?, pill.choices.sound);
            let stop_requests = pill.stop_requests.clone();
            // The user has asked for the stream, so it is fine that a locked keyring asks them to unlock it.
            let read_address = || {
                keyring::read_secret(ADDRESS_SECRET.0, ADDRESS_SECRET.1, UNLOCK_TIME_LIMIT_SECONDS)
                    .filter(|address| is_address(address))
            };
            Some(Box::new(move || {
                recorder::start_stream(&source, sound, read_address, bitrate, &stop_requests)
            }))
        });
    }

    /// Turns the replay buffer or the stream on or off. `prepare` prepares the work here, and returns what is
    /// then run on another thread.
    fn set_recorder(
        &mut self,
        kind: RecorderKind,
        is_on: bool,
        prepare: impl FnOnce(&Self) -> Option<RecorderStart>,
    ) {
        self.stop_requests.set(kind, !is_on);
        if self.busy_steps.contains_key(&kind) || is_on == self.recorders.contains_key(&kind) {
            return;
        }
        if is_on {
            let Some(start_recorder) = prepare(self) else { return };
            self.busy_steps.insert(kind, BusyStep::Starting);
            self.work.start(move || WorkResult::RecorderChanged(kind, start_recorder()));
        } else {
            self.recorders.remove(&kind);
            self.stop_recorder(kind);
        }
    }

    /// Stops the replay buffer or the stream.
    fn stop_recorder(&mut self, kind: RecorderKind) {
        self.busy_steps.insert(kind, BusyStep::Stopping);
        self.work.start(move || {
            recorder::stop_recorder(kind);
            WorkResult::RecorderChanged(kind, Ok(None))
        });
    }

    /// Whether the recorder is on, or will be when it has started.
    fn is_on_or_starting(&self, kind: RecorderKind) -> bool {
        let is_starting = self.busy_steps.get(&kind) == Some(&BusyStep::Starting);
        self.recorders.contains_key(&kind) || is_starting && !self.stop_requests.contains(kind)
    }

    fn save_replay(&self) {
        let failure_title = self.t("the_replay_couldn_t_be_saved");
        if !self.recorders.contains_key(&RecorderKind::Replay) {
            return notification::show(
                "video-x-generic",
                false,
                &failure_title,
                &self.t("the_replay_buffer_isn_t_on"),
            );
        }
        let (title, buttons) = (self.t("replay_saved"), self.notification_buttons("open"));
        thread::spawn(move || match recorder::save_replay() {
            Ok(file) => offer_to_open("video-x-generic", &title, &file, &buttons),
            Err(e) => notification::show("dialog-error", true, &failure_title, &e),
        });
    }

    /// The buttons in the notification about a capture. `first_button` is "open" or "edit", and the second button
    /// opens the folder.
    fn notification_buttons(&self, first_button: &'static str) -> Vec<(&'static str, String)> {
        vec![(first_button, self.t(first_button)), ("folder", self.t("open_folder"))]
    }

    // ── the stream's address ──

    fn check_address(&self) {
        self.work
            .start(|| WorkResult::AddressChecked(keyring::has_secret(ADDRESS_SECRET.0, ADDRESS_SECRET.1)));
    }

    /// Saves the stream's address. If `key` is empty, the saved address is removed.
    fn save_address(&mut self, service: Service, key: &str) {
        let address = format!("{}{key}", service.address_prefix());
        if !key.is_empty() && !is_address(&address) {
            self.stream_message_key = Some("that_isn_t_an_rtmp_address");
            return;
        }
        let is_removed = key.is_empty();
        self.work.start(move || {
            let (service, account) = ADDRESS_SECRET;
            let result = if is_removed {
                keyring::remove_secret(service, account, UNLOCK_TIME_LIMIT_SECONDS)
            } else {
                keyring::save_secret(
                    service,
                    account,
                    "ostrobar: the stream address",
                    &address,
                    UNLOCK_TIME_LIMIT_SECONDS,
                )
            };
            match result {
                Ok(()) => WorkResult::AddressSaved(
                    Some(!is_removed),
                    is_removed.then_some("the_streaming_address_is_gone"),
                ),
                Err(_) => {
                    let has_address = keyring::has_secret(service, account);
                    WorkResult::AddressSaved(has_address, Some("the_secret_service_didn_t_take"))
                }
            }
        });
    }

    // ── as time passes ──

    /// Shows the next number of the countdown. After the last one, the recording starts.
    fn advance_countdown(&mut self, bar: &Bar) -> io::Result<()> {
        let Some(countdown) = &mut self.countdown else { return Ok(()) };
        countdown.seconds_left -= 1;
        countdown.next_at += SECOND_MS;
        if countdown.seconds_left > 0 {
            let text = countdown.seconds_left.to_string();
            return bar.send(&FromPill::Large { spoken: text.clone(), text });
        }
        bar.send(&FromPill::Large { text: String::new(), spoken: String::new() })?;
        if let Some(countdown) = self.countdown.take() {
            self.start_recording(countdown.recording, DISAPPEAR_TIME);
        }
        Ok(())
    }

    fn start_recording(&mut self, recording: PreparedRecording, delay: Duration) {
        self.busy_steps.insert(RecorderKind::Recording, BusyStep::Starting);
        self.work.start(move || {
            thread::sleep(delay);
            WorkResult::RecorderChanged(RecorderKind::Recording, recording.start().map(Some))
        });
    }

    fn handle_result(&mut self, bar: &Bar, result: WorkResult) -> io::Result<()> {
        match result {
            WorkResult::ScreenshotTaken(Ok(None)) => {}
            WorkResult::ScreenshotTaken(Ok(Some(file))) => {
                self.last_screenshot = Some(file.clone());
                file::save(&self.folder.join("last-screenshot.json"), &self.last_screenshot);
                let title = self.t("screenshot_saved");
                let mut buttons = self.notification_buttons("edit");
                buttons.retain(|(name, _)| *name != "edit" || ostrobar_pill::is_installed("satty"));
                thread::spawn(move || offer_to_open(&file.to_string_lossy(), &title, &file, &buttons));
            }
            WorkResult::ScreenshotTaken(Err(e)) => self.notify_failure("the_screenshot_failed", &e),
            WorkResult::RecordingPrepared(Ok(Some(recording)))
                if self.stop_requests.contains(RecorderKind::Recording) =>
            {
                self.busy_steps.remove(&RecorderKind::Recording);
                thread::spawn(move || recording.cancel());
            }
            WorkResult::RecordingPrepared(Ok(Some(recording))) => {
                let seconds = number_setting(self.settings(), "countdownSeconds", 0..=60);
                if seconds == 0 {
                    self.start_recording(recording, Duration::ZERO);
                } else {
                    self.countdown =
                        Some(Countdown { seconds_left: seconds, next_at: now() + SECOND_MS, recording });
                    let spoken =
                        self.texts.t("recording_starts_in_seconds", &[("count", (seconds as f64).into())]);
                    bar.send(&FromPill::Large { text: seconds.to_string(), spoken })?;
                }
            }
            WorkResult::RecordingPrepared(result) => {
                self.busy_steps.remove(&RecorderKind::Recording);
                result.err().into_iter().for_each(|e| self.notify_failure("the_recording_failed", &e));
            }
            WorkResult::RecorderChanged(kind, result) => {
                self.busy_steps.remove(&kind);
                match result {
                    Ok(Some(recorder)) if self.stop_requests.contains(kind) => {
                        if kind == RecorderKind::Recording {
                            self.finish_recording(recorder);
                        } else {
                            self.stop_recorder(kind);
                        }
                    }
                    Ok(Some(recorder)) => {
                        self.recorders.insert(kind, recorder);
                        self.next_check_at = now() + CHECK_INTERVAL_MS / 2;
                        self.announce(bar, started_key(kind))?;
                    }
                    Ok(None) => self.announce(bar, ended_key(kind))?,
                    Err(e) => self.notify_failure(failure_key(kind), &e),
                }
            }
            WorkResult::RecordingStopped(result) => {
                self.busy_steps.remove(&RecorderKind::Recording);
                match result {
                    Ok(file) => {
                        let (title, buttons) = (self.t("recording_saved"), self.notification_buttons("open"));
                        thread::spawn(move || offer_to_open("video-x-generic", &title, &file, &buttons));
                    }
                    Err(e) => self.notify_failure("the_recording_failed", &e),
                }
            }
            WorkResult::RecordersChecked(running_states) => {
                self.is_checking = false;
                self.next_check_at = now() + CHECK_INTERVAL_MS;
                for kind in
                    running_states.into_iter().filter_map(|(kind, is_running)| (!is_running).then_some(kind))
                {
                    // If it is no longer in the list, it was stopped in the meantime.
                    let Some(recorder) = self.recorders.remove(&kind) else { continue };
                    if kind == RecorderKind::Recording {
                        // The recording ended by itself, but the file may still be complete.
                        self.finish_recording(recorder);
                    } else {
                        self.announce(bar, ended_key(kind))?;
                        self.busy_steps.insert(kind, BusyStep::Stopping);
                        self.work.start(move || {
                            WorkResult::RecorderChanged(kind, Err(recorder::clean_up_ended(kind, &recorder)))
                        });
                    }
                }
            }
            WorkResult::AddressChecked(has_address) => {
                self.can_stream = has_address.unwrap_or(self.can_stream);
            }
            WorkResult::AddressSaved(has_address, message_key) => {
                self.can_stream = has_address.unwrap_or(self.can_stream);
                if message_key.is_some() || self.asked_service.is_some() && has_address == Some(true) {
                    self.asked_service = None;
                }
                self.stream_message_key =
                    message_key.or(self.stream_message_key.filter(|_| self.asked_service.is_some()));
            }
        }
        Ok(())
    }

    /// Notifies the user that something failed. `reason` is the recorder's own message. It is empty if the
    /// stream has no address.
    fn notify_failure(&self, title_key: &str, reason: &str) {
        let not_set_up = self.t("not_set_up_yet");
        let reason = if reason.is_empty() && title_key == failure_key(RecorderKind::Stream) {
            &not_set_up
        } else {
            reason
        };
        notification::show("dialog-error", true, &self.t(title_key), reason);
    }

    /// Tells screen readers what happened. Others can see it on the tab.
    fn announce(&self, bar: &Bar, key: &str) -> io::Result<()> {
        if key.is_empty() {
            return Ok(());
        }
        bar.send(&FromPill::Large { text: String::new(), spoken: self.t(key) })
    }

    fn send_views(&mut self, bar: &Bar) -> io::Result<()> {
        let now = now();
        let running_seconds = |kind| {
            self.recorders
                .get(&kind)
                .map(|recorder: &RunningRecorder| ((now - recorder.started) / SECOND_MS).max(0))
        };
        for (instance, settings) in &self.instances {
            let view_data = ViewData {
                texts: &self.texts,
                countdown_seconds_left: self.countdown.as_ref().map(|countdown| countdown.seconds_left),
                recorded_seconds: running_seconds(RecorderKind::Recording),
                streamed_seconds: running_seconds(RecorderKind::Stream),
                is_replay_on: self.recorders.contains_key(&RecorderKind::Replay),
                // The pill's own capture through the screen picker also looks like a shared screen, so it
                // isn't counted.
                is_screen_shared: self.screen_share.is_shared()
                    && !self.recorders.values().any(|recorder| recorder.portal)
                    && self.busy_steps.is_empty(),
                sound: self.choices.sound,
                is_whole_screen: self.choices.screen,
                countdown_seconds: number_setting(settings, "countdownSeconds", 0..=60),
                replay_seconds: number_setting(settings, "replaySeconds", 5..=3_600),
                can_stream: self.can_stream,
                asked_service: self.asked_service,
                stream_message_key: self.stream_message_key,
                captures: self.captures.as_ref(),
                hides_something: self.may_hide_something(),
                shows_everything_now: self.recorders.values().any(|recorder| !recorder.portal),
                last_screenshot: self
                    .last_screenshot
                    .as_deref()
                    .filter(|file| !self.open_places.is_empty() && file.is_file()),
                receivers: &self.receivers,
            };
            let views = [(Part::Tab, view_data.tab()), (Part::Peek, view_data.card())];
            self.sent_views.show(bar, &Place::for_instance(instance.clone()), views)?;
        }
        Ok(())
    }
}

/// Starts the replay buffer or the stream, or returns why it couldn't.
type RecorderStart = Box<dyn FnOnce() -> Result<Option<RunningRecorder>, String> + Send>;

fn started_key(kind: RecorderKind) -> &'static str {
    match kind {
        RecorderKind::Recording => "recording_started",
        RecorderKind::Replay => "replay_buffer_on",
        RecorderKind::Stream => "live",
    }
}

/// The text to say when something has ended. It is empty for a recording, because that gets a notification.
fn ended_key(kind: RecorderKind) -> &'static str {
    match kind {
        RecorderKind::Recording => "",
        RecorderKind::Replay => "replay_buffer_off",
        RecorderKind::Stream => "stream_ended",
    }
}

fn failure_key(kind: RecorderKind) -> &'static str {
    match kind {
        RecorderKind::Recording => "the_recording_failed",
        RecorderKind::Replay => "replays_couldn_t_start",
        RecorderKind::Stream => "the_stream_couldn_t_start",
    }
}

/// Says which folder can't be used, and names the setting as the settings window does.
fn unusable_folder_text(texts: &Texts, folder: &Path, setting: &str) -> String {
    let setting_name = texts.t(&format!("setting.{setting}"), &[]);
    let values =
        [("folder", folder.to_string_lossy().as_ref().into()), ("setting", setting_name.as_str().into())];
    texts.t("cant_save_in", &values)
}

fn file_name(file: &Path) -> String {
    file.file_name().unwrap_or_default().to_string_lossy().into()
}

/// Whether this is a complete stream address, such as `rtmp://server/app/key` or the same with `rtmps`.
fn is_address(address: &str) -> bool {
    let rest = ["rtmp://", "rtmps://"].iter().find_map(|prefix| address.strip_prefix(prefix));
    let server_and_key = rest.and_then(|rest| rest.split_once('/'));
    server_and_key.is_some_and(|(server, key)| !server.is_empty() && !key.trim_matches('/').is_empty())
        && !address.contains(char::is_whitespace)
}

/// Shows a notification about a saved file, waits for the user's answer, and does what they chose.
fn offer_to_open(icon: &str, title: &str, file: &Path, buttons: &[(&str, String)]) {
    let path = file.to_string_lossy();
    match notification::show_with_buttons(icon, title, &file_name(file), buttons).as_deref() {
        Some("edit") => {
            let copy_options = ["--copy-command", "wl-copy", "--early-exit"];
            launch(
                &[&["satty", "--filename", &path, "--output-filename", &path], &copy_options[..]].concat(),
            );
        }
        Some("open") => launch(&["xdg-open", &path]),
        Some("folder") => launch(&["xdg-open", &file.parent().unwrap_or(file).to_string_lossy()]),
        _ => {}
    }
}

/// Returns when the time that something has been going on changes on the bar. The replay buffer shows no time.
fn next_shown_second<'a>(
    mut recorders: impl Iterator<Item = &'a RecorderKind>,
    is_visible: bool,
    now: i64,
) -> Option<i64> {
    let shows_time = is_visible && recorders.any(|kind| *kind != RecorderKind::Replay);
    shows_time.then(|| (now / SECOND_MS + 1) * SECOND_MS)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ostrobar_protocol::message::Surroundings;

    #[test]
    fn a_folder_that_cant_be_used_is_explained() {
        let texts = load_texts(&Surroundings { language: "en".into(), ..Surroundings::default() });
        assert_eq!(
            unusable_folder_text(&texts, Path::new("/nowhere"), "shotFolder"),
            "Can't save in /nowhere. Change Screenshot folder under ⚙ → Pills"
        );
        assert_eq!(texts.t(failure_key(RecorderKind::Replay), &[]), "Replays couldn't be turned on");
    }

    #[test]
    fn the_seconds_are_only_counted_when_they_can_be_seen() {
        let next_second =
            |kinds: &[RecorderKind], is_visible| next_shown_second(kinds.iter(), is_visible, 1_500);
        assert_eq!(next_second(&[RecorderKind::Replay, RecorderKind::Recording], true), Some(2_000));
        assert_eq!(next_second(&[RecorderKind::Recording], false), None);
        assert_eq!(next_second(&[RecorderKind::Replay], true), None);
    }

    #[test]
    fn stream_addresses_are_checked() {
        assert!(is_address("rtmp://live.twitch.tv/app/live_1") && is_address("rtmps://a:443/x/y"));
        assert!(
            ["", "rtmp://", "rtmp://a", "rtmp://a/", "https://a/b", "rtmp://a/b c"]
                .iter()
                .all(|address| !is_address(address))
        );
    }

    #[test]
    fn with_stand_in_programs() {
        for name in [
            "a_recorder_that_was_left_is_stopped",
            "a_recording_can_be_stopped_while_it_starts",
            "a_stream_can_be_stopped_while_it_starts",
            "a_stream_isnt_started_if_it_was_stopped_while_the_keyring_asked",
            "the_screen_picker_closes_when_the_stream_is_stopped",
            "a_second_press_doesnt_spoil_the_recording",
            "a_recorder_ends_though_its_file_cant_be_moved",
            "the_form_for_the_stream_key_stays_when_the_address_has_been_checked",
        ] {
            stand_ins::run_test(&format!("tests::{name}"));
        }
    }

    /// Returns `None` if the user's own recorders could be reached.
    fn test_pill() -> Option<(PathBuf, Bar, Pill)> {
        let folder = stand_ins::folder()?;
        let mut bar = Bar::stand_in();
        let start = Start::for_test(&mut bar, "capture", json!({})).expect("a start");
        Some((folder, bar, Pill::new(start)))
    }

    fn unit_file(folder: &Path, kind: &str) -> PathBuf {
        folder.join(format!("ostrobar-{kind}.running"))
    }

    fn sent_signals(folder: &Path) -> String {
        std::fs::read_to_string(folder.join("signals")).unwrap_or_default()
    }

    /// Handles what the other threads have done, until nothing is being started or stopped.
    fn wait_until_ready(pill: &mut Pill, bar: &Bar) {
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        while !pill.busy_steps.is_empty() {
            assert!(std::time::Instant::now() < deadline, "it takes too long");
            thread::sleep(Duration::from_millis(20));
            while let Some(result) = pill.work.take_result() {
                pill.handle_result(bar, result).expect("handled");
            }
        }
    }

    #[test]
    #[ignore = "with_stand_in_programs runs it"]
    fn a_recorder_that_was_left_is_stopped() {
        let Some(folder) = stand_ins::folder() else { return };
        let started_recorder = serde_json::to_vec(&RunningRecorder::default()).expect("JSON");
        std::fs::create_dir_all(folder.join("ostrobar/capture")).expect("a folder");
        std::fs::write(folder.join("ostrobar/capture/ostrobar-replay.json"), started_recorder)
            .expect("saved");
        let kinds = ["recording", "replay", "stream"];
        kinds.iter().for_each(|kind| std::fs::write(unit_file(&folder, kind), "").expect("a unit"));
        let Some((_, _bar, pill)) = test_pill() else { return };
        assert_eq!(pill.recorders.keys().collect::<Vec<_>>(), [&RecorderKind::Replay]);
        assert_eq!(kinds.map(|kind| unit_file(&folder, kind).exists()), [false, true, false]);
    }

    #[test]
    #[ignore = "with_stand_in_programs runs it"]
    fn a_recording_can_be_stopped_while_it_starts() {
        let Some((folder, bar, mut pill)) = test_pill() else { return };
        pill.start_recording(
            PreparedRecording::for_test(folder.join("mine.mp4")),
            Duration::from_millis(200),
        );
        pill.stop_recording(&bar).expect("handled");
        wait_until_ready(&mut pill, &bar);
        assert!(pill.recorders.is_empty() && !unit_file(&folder, "recording").exists());
    }

    #[test]
    #[ignore = "with_stand_in_programs runs it"]
    fn a_stream_can_be_stopped_while_it_starts() {
        let Some((folder, bar, mut pill)) = test_pill() else { return };
        let unit = unit_file(&folder, "stream");
        let start_slowly = move || {
            thread::sleep(Duration::from_millis(200));
            std::fs::write(unit, "").expect("a unit");
            Ok(Some(RunningRecorder::default()))
        };
        pill.set_recorder(RecorderKind::Stream, true, |_| Some(Box::new(start_slowly)));
        pill.run_command(&bar, "setStream", Some("off")).expect("handled");
        wait_until_ready(&mut pill, &bar);
        assert!(pill.recorders.is_empty() && !unit_file(&folder, "stream").exists());
    }

    /// Turns the stream on, with a keyring that answers after this time.
    fn turn_stream_on(pill: &mut Pill, source: Source, keyring_time: Duration) {
        pill.set_recorder(RecorderKind::Stream, true, |pill| {
            let stop_requests = pill.stop_requests.clone();
            let read_address = move || {
                thread::sleep(keyring_time);
                Some("rtmp://example.com/live/key".to_owned())
            };
            Some(Box::new(move || {
                recorder::start_stream(&source, Sound::None, read_address, 1_000, &stop_requests)
            }))
        });
    }

    #[test]
    #[ignore = "with_stand_in_programs runs it"]
    fn a_stream_isnt_started_if_it_was_stopped_while_the_keyring_asked() {
        let Some((folder, bar, mut pill)) = test_pill() else { return };
        turn_stream_on(&mut pill, Source::Screen("DP-1".into()), Duration::from_millis(200));
        pill.run_command(&bar, "setStream", Some("off")).expect("handled");
        wait_until_ready(&mut pill, &bar);
        assert!(pill.recorders.is_empty() && !unit_file(&folder, "stream").exists());
        assert_eq!(sent_signals(&folder), "", "it was never started, so nothing had to be stopped");
        // It can still be turned on.
        turn_stream_on(&mut pill, Source::Screen("DP-1".into()), Duration::ZERO);
        wait_until_ready(&mut pill, &bar);
        assert!(pill.recorders.contains_key(&RecorderKind::Stream) && unit_file(&folder, "stream").exists());
    }

    #[test]
    #[ignore = "with_stand_in_programs runs it"]
    fn the_screen_picker_closes_when_the_stream_is_stopped() {
        let Some((folder, bar, mut pill)) = test_pill() else { return };
        turn_stream_on(&mut pill, Source::Portal, Duration::ZERO);
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        while !unit_file(&folder, "stream").exists() {
            assert!(std::time::Instant::now() < deadline, "the picker isn't shown");
            thread::sleep(Duration::from_millis(20));
        }
        pill.run_command(&bar, "setStream", Some("off")).expect("handled");
        wait_until_ready(&mut pill, &bar);
        assert!(pill.recorders.is_empty() && !unit_file(&folder, "stream").exists());
        assert_eq!(sent_signals(&folder), "KILL ostrobar-stream\n");
    }

    #[test]
    #[ignore = "with_stand_in_programs runs it"]
    fn a_second_press_doesnt_spoil_the_recording() {
        let Some((folder, bar, mut pill)) = test_pill() else { return };
        std::fs::write(unit_file(&folder, "recording"), "").expect("a unit");
        pill.recorders.insert(RecorderKind::Recording, RunningRecorder::default());
        pill.stop_recording(&bar).expect("handled");
        thread::sleep(Duration::from_millis(100));
        pill.stop_recording(&bar).expect("handled");
        wait_until_ready(&mut pill, &bar);
        assert_eq!(sent_signals(&folder), "INT ostrobar-recording\n");
    }

    #[test]
    #[ignore = "with_stand_in_programs runs it"]
    fn a_recorder_ends_though_its_file_cant_be_moved() {
        let Some(folder) = stand_ins::folder() else { return };
        std::fs::write(unit_file(&folder, "recording"), "").expect("a unit");
        let file = folder.join("gone/mine.mp4");
        let mut recorder = RunningRecorder::default();
        (recorder.file, recorder.portal) = (file, true);
        recorder::stop_recording(&recorder).expect_err("the folder is gone");
        assert_eq!(sent_signals(&folder), "INT ostrobar-recording\n");
    }

    #[test]
    #[ignore = "with_stand_in_programs runs it"]
    fn the_form_for_the_stream_key_stays_when_the_address_has_been_checked() {
        let Some((_, bar, mut pill)) = test_pill() else { return };
        pill.asked_service = Some(Service::Twitch);
        pill.handle_result(&bar, WorkResult::AddressChecked(Some(true))).expect("handled");
        assert!(pill.can_stream && pill.asked_service.is_some());
    }
}
