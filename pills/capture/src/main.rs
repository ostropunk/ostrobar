//! Screenshots, recordings, the last seconds saved, and live streaming.

mod recorder;
mod shared;
mod shot;
mod view;

use ostrobar_pill::{
    Bar, Hello, Next, Settings, Words, Work, compositor, file, keyring, launch, notice, now, number, stamp,
    words,
};
use ostrobar_protocol::{
    message::{FromPill, Parcel, Place, Receiver, Surroundings, ToPill, Value},
    view::Part,
};
use recorder::{ALL, Going, Kind, Ready, Sound, Source};
use serde::{Deserialize, Serialize};
use serde_json::{Value as Json, json};
use shared::Shared;
use shot::Of;
use std::{
    collections::{BTreeMap, HashSet},
    io,
    path::{Path, PathBuf},
    thread,
    time::Duration,
};
use view::{SERVICES, Service, Shown};

const COMMANDS: [&str; 11] = [
    "toggle",
    "shot",
    "record",
    "stop",
    "replay",
    "setReplay",
    "replayState",
    "save",
    "stream",
    "setStream",
    "streamState",
];
/// How often those that are going are looked at: one may end by itself.
const LOOKS: i64 = 2_000;
const SECOND: i64 = 1_000;
/// From a card closing, or the last number, until neither is on the screen.
const GONE: Duration = Duration::from_millis(300);
/// Where the stream's address is kept, with its key: in the keyring, and nowhere else.
const SECRET: (&str, &str) = ("ostrobar-stream", "default");
/// So long the user has to unlock that, in seconds.
const UNLOCKS: u32 = 120;

/// What's chosen in the card, for the next time too.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Choices {
    /// The last recording was of the whole screen, not an area.
    screen: bool,
    sound: Sound,
}

/// What came of something that took a while.
enum Done {
    Shot(Result<Option<PathBuf>, String>),
    /// It's picked what to record.
    Picked(Result<Option<Ready>, String>),
    Began(Kind, Result<Option<Going>, String>),
    Ended(Result<PathBuf, String>),
    /// Those that are still going.
    Looked(Vec<(Kind, bool)>),
    /// The stream has an address, and what's said of it.
    Address(bool, Option<&'static str>),
}

/// The numbers before a recording.
struct Count {
    left: i64,
    next: i64,
    ready: Ready,
}

struct Pill {
    surroundings: Surroundings,
    words: Words,
    instances: BTreeMap<String, Settings>,
    folder: PathBuf,
    choices: Choices,
    work: Work<Done>,
    shared: Shared,
    going: BTreeMap<Kind, Going>,
    /// Those being begun or ended: nothing else is done with them meanwhile.
    busy: HashSet<Kind>,
    looking: bool,
    looks: i64,
    count: Option<Count>,
    /// The last screenshot.
    last: Option<PathBuf>,
    open: HashSet<Place>,
    takers: Vec<Receiver>,
    request: u64,
    without_bar: bool,
    without_notices: bool,
    can_stream: bool,
    asks: Option<Service>,
    said: Option<&'static str>,
}

fn main() -> io::Result<()> {
    let mut bar = Bar::connect();
    let surroundings = Surroundings::default();
    let waker = bar.waker()?;
    let mut pill = Pill {
        words: words(&surroundings),
        surroundings,
        instances: BTreeMap::new(),
        folder: PathBuf::new(),
        choices: Choices::default(),
        work: Work::new(waker.clone()),
        shared: Shared::watch(waker),
        going: ALL.iter().filter_map(|kind| Some((*kind, kind.going()?))).collect(),
        busy: HashSet::new(),
        looking: false,
        looks: 0,
        count: None,
        last: None,
        open: HashSet::new(),
        takers: Vec::new(),
        request: 0,
        without_bar: false,
        without_notices: false,
        can_stream: false,
        asks: None,
        said: None,
    };
    loop {
        let changed = match bar.next_by(pill.next())? {
            Next::End => return Ok(()),
            Next::Time => pill.look_around(&bar)?,
            Next::Message(message) => pill.hear(&bar, *message)?,
        };
        if changed {
            pill.show(&bar)?;
        }
    }
}

impl Pill {
    fn next(&self) -> Option<i64> {
        let tick = self.going.keys().any(|kind| *kind != Kind::Replay).then(|| (now() / SECOND + 1) * SECOND);
        let looks = (!self.going.is_empty() && !self.looking).then_some(self.looks);
        let count = self.count.as_ref().map(|count| count.next);
        [tick, looks, count].into_iter().flatten().min()
    }

    fn t(&self, key: &str) -> String {
        self.words.t(key, &[])
    }

    /// The first entry's settings: what there is one of for all.
    fn settings(&self) -> Settings {
        self.instances.values().next().cloned().unwrap_or_default()
    }

    fn hear(&mut self, bar: &Bar, message: ToPill) -> io::Result<bool> {
        match message {
            ToPill::Hello { instances, surroundings, state_dir, .. } => {
                self.words = words(&surroundings);
                self.surroundings = surroundings;
                self.instances = instances;
                self.folder = PathBuf::from(state_dir);
                self.choices = file::read(&self.folder.join("choices.json"));
                self.last = file::read(&self.folder.join("last.json"));
                bar.hello_with(Hello { commands: &COMMANDS, manages: true, ..Hello::default() })?;
                self.ask_left_out(bar)?;
                self.look_for_address();
            }
            ToPill::Settings { instances } => self.instances = instances,
            ToPill::Surroundings { surroundings } if surroundings != self.surroundings => {
                self.words = words(&surroundings);
                self.surroundings = surroundings;
            }
            ToPill::Changed => {
                self.ask_left_out(bar)?;
                return Ok(false);
            }
            ToPill::Managed { result: Ok(told), .. } if told["settings"].is_object() => {
                let is = |key: &str| told["settings"]["captures"][key] == true;
                (self.without_bar, self.without_notices) = (is("noBar"), is("noNotifications"));
            }
            ToPill::Managed { result: Err(e), .. } => {
                eprintln!("the bar: {e}");
                return Ok(false);
            }
            ToPill::Opened { place, .. } => {
                if self.open.is_empty() {
                    self.look_for_address();
                }
                self.open.insert(place);
                self.ask_takers(bar)?;
            }
            ToPill::Closed { place, .. } => {
                self.open.remove(&place);
                if self.open.is_empty() {
                    (self.asks, self.said) = (None, None);
                }
            }
            ToPill::Targets { targets, .. } => self.takers = targets,
            ToPill::Sent { id: Some(_), .. } => {
                self.close(bar)?;
                return Ok(false);
            }
            ToPill::Action { place, action, value } => self.act(bar, &place, &action, value)?,
            ToPill::Call { request, command, args } => {
                let (ok, says) = self.told(bar, &command, args.first().map(String::as_str))?;
                bar.reply(request, ok, says)?;
            }
            ToPill::Forget => {
                self.last = None;
                file::keep(&self.folder.join("last.json"), &self.last);
            }
            _ => return Ok(false),
        }
        Ok(true)
    }

    fn act(&mut self, bar: &Bar, place: &Place, action: &str, value: Option<Value>) -> io::Result<()> {
        let (what, which) = action.split_once(':').unwrap_or((action, ""));
        match what {
            "shot" => {
                if let Some(of) = Of::read(which) {
                    self.shoot(bar, of)?;
                }
            }
            "record" => {
                self.choose(Choices { screen: which == "screen", ..self.choices });
                self.record(bar)?;
            }
            "stop" => self.stop(bar)?,
            "sound" => {
                let sound = serde_json::from_value(which.into()).unwrap_or_default();
                self.choose(Choices { sound, ..self.choices });
            }
            "countIn" => {
                let value = which.parse::<i64>().ok().map_or(Json::Null, Json::from);
                let (instance, setting) = (place.instance.clone(), "countIn".into());
                bar.send(&FromPill::Set { instance, setting, value })?;
            }
            "replay" => self.set_replay(!self.going.contains_key(&Kind::Replay)),
            "save" => {
                self.close(bar)?;
                self.save();
            }
            "stream" => self.set_stream(!self.going.contains_key(&Kind::Stream)),
            "setUp" => {
                (self.asks, self.said) = (Some(Service::Twitch), None);
                self.show(bar)?;
                bar.send(&FromPill::Open { place: place.clone(), part: Part::Full })?;
            }
            "service" => self.asks = SERVICES.into_iter().find(|one| one.name() == which),
            "address" => {
                if let (Some(Value::Secret { secret }), Some(service)) = (value, self.asks) {
                    self.keep_address(service, secret.trim());
                }
            }
            "cancel" => (self.asks, self.said) = (None, None),
            "withoutBar" => self.leave_out(bar, "noBar", value == Some(Value::Bool(true)))?,
            "withoutNotices" => self.leave_out(bar, "noNotifications", value == Some(Value::Bool(true)))?,
            "last" => {
                if let Some(last) = &self.last {
                    launch(&["xdg-open", &last.to_string_lossy()]);
                }
                self.close(bar)?;
            }
            "send" => {
                if let Some(last) = &self.last {
                    self.request += 1;
                    let (data, label) = (last.to_string_lossy().into(), name(last));
                    let parcel = Parcel { kind: "picture".into(), data, label, key: None };
                    bar.send(&FromPill::Send { request: self.request, to: which.into(), parcel })?;
                }
            }
            _ => {}
        }
        Ok(())
    }

    /// A command's answer, and whether it's one.
    fn told(&mut self, bar: &Bar, command: &str, with: Option<&str>) -> io::Result<(bool, String)> {
        let kind = if command.to_lowercase().contains("stream") { Kind::Stream } else { Kind::Replay };
        let is = self.going.contains_key(&kind);
        let wanted = match command {
            "toggle" => {
                let first = self.instances.keys().next().cloned().unwrap_or_default();
                bar.send(&match self.open.iter().next() {
                    Some(place) => FromPill::Close { place: place.clone() },
                    None => FromPill::Open { place: Place::of(first), part: Part::Full },
                })?;
                return Ok((true, String::new()));
            }
            "shot" => {
                let Some(of) = with.and_then(Of::read) else {
                    return Ok((false, "shot area|window|screen".into()));
                };
                self.shoot(bar, of)?;
                return Ok((true, String::new()));
            }
            "record" | "stop" => {
                if command == "record" {
                    self.record(bar)?
                } else {
                    self.stop(bar)?
                }
                return Ok((true, String::new()));
            }
            "save" => {
                self.save();
                return Ok((true, String::new()));
            }
            "replay" | "stream" => !is,
            "setReplay" | "setStream" => match with {
                Some("true" | "on") => true,
                Some("false" | "off") => false,
                _ => return Ok((false, format!("{command} true|false"))),
            },
            _ => is,
        };
        if wanted != is {
            if kind == Kind::Stream { self.set_stream(wanted) } else { self.set_replay(wanted) }
        }
        Ok((true, if wanted { "on" } else { "off" }.into()))
    }

    // ── the bar's own: what captures leave out ──

    fn manage(&mut self, bar: &Bar, command: &str, data: Json) -> io::Result<()> {
        self.request += 1;
        bar.send(&FromPill::Manage { request: self.request, command: command.into(), data })
    }

    fn ask_left_out(&mut self, bar: &Bar) -> io::Result<()> {
        self.manage(bar, "get", json!(["settings"]))
    }

    fn leave_out(&mut self, bar: &Bar, what: &str, on: bool) -> io::Result<()> {
        let value = if on { Json::Bool(true) } else { Json::Null };
        self.manage(bar, "set", json!({ "key": "captures", "member": what, "value": value }))
    }

    fn ask_takers(&mut self, bar: &Bar) -> io::Result<()> {
        self.request += 1;
        bar.send(&FromPill::Targets { request: self.request, kind: "picture".into() })
    }

    /// The screen as it is holds the bar whatever the compositor is told: what's left out is so only through the screen
    /// picker.
    fn screen(&self) -> Option<Source> {
        if self.without_bar || self.without_notices {
            return Some(Source::Portal);
        }
        compositor::current().and_then(|c| c.focused_screen()).map(Source::Screen)
    }

    // ── doing ──

    /// The card, so that it isn't in what's captured.
    fn close(&mut self, bar: &Bar) -> io::Result<bool> {
        let was = !self.open.is_empty();
        for place in &self.open {
            bar.send(&FromPill::Close { place: place.clone() })?;
        }
        Ok(was)
    }

    fn choose(&mut self, choices: Choices) {
        self.choices = choices;
        file::keep(&self.folder.join("choices.json"), &choices);
    }

    /// Where a capture goes; told if it can't.
    fn folder(&self, setting: &str, desktops: &str, within: &str, failed: &str) -> Option<PathBuf> {
        let settings = self.settings();
        let said = settings.get(setting).and_then(Json::as_str).unwrap_or_default();
        let folder = shot::folder(said, desktops, within);
        folder
            .map_err(|folder| {
                let about =
                    [("folder", folder.to_string_lossy().as_ref().into()), ("setting", setting.into())];
                notice::tell("dialog-error", true, &self.t(failed), &self.words.t("cant_save_in", &about));
            })
            .ok()
    }

    fn videos(&self, failed: &str) -> Option<PathBuf> {
        self.folder("videoFolder", "VIDEOS", "", failed)
    }

    fn shoot(&mut self, bar: &Bar, of: Of) -> io::Result<()> {
        let within = self.t("screenshots");
        let Some(folder) = self.folder("shotFolder", "PICTURES", &within, "the_screenshot_failed") else {
            return Ok(());
        };
        let file = shot::fresh(&folder, &stamp(now()), "png");
        let wait = if self.close(bar)? { GONE } else { Duration::ZERO };
        self.work.start(move || {
            thread::sleep(wait);
            Done::Shot(shot::take(of, &file).map(|taken| taken.then_some(file)))
        });
        Ok(())
    }

    /// Starts one as the last was, or stops it.
    fn record(&mut self, bar: &Bar) -> io::Result<()> {
        let kind = Kind::Recording;
        if self.going.contains_key(&kind) || self.count.is_some() || self.busy.contains(&kind) {
            return self.stop(bar);
        }
        let from = if self.choices.screen { self.screen() } else { Some(Source::Area) };
        let (Some(from), Some(folder)) = (from, self.videos("the_recording_failed")) else { return Ok(()) };
        let file = shot::fresh(&folder, &stamp(now()), "mp4");
        let (sound, wait) = (self.choices.sound, if self.close(bar)? { GONE } else { Duration::ZERO });
        self.busy.insert(kind);
        self.work.start(move || {
            thread::sleep(wait);
            Done::Picked(recorder::pick(&from, sound, file))
        });
        Ok(())
    }

    fn stop(&mut self, bar: &Bar) -> io::Result<()> {
        let kind = Kind::Recording;
        if let Some(count) = self.count.take() {
            count.ready.drop_it();
            self.busy.remove(&kind);
            let spoken = self.t("count_in_cancelled");
            bar.send(&FromPill::Large { text: String::new(), spoken })?;
        } else if let Some(going) = self.going.remove(&kind) {
            self.busy.insert(kind);
            self.work.start(move || Done::Ended(recorder::stop_recording(&going)));
        } else if self.busy.contains(&kind) {
            thread::spawn(recorder::stop_picking);
        }
        Ok(())
    }

    fn set_replay(&mut self, on: bool) {
        let settings = self.settings();
        let seconds = number(&settings, "replaySeconds", 5..=3_600);
        self.set_going(Kind::Replay, on, |pill| {
            let (from, sound) = (pill.screen()?, pill.choices.sound);
            let folder = pill.videos("the_replay_couldn_t_be_saved")?;
            Some(Box::new(move || recorder::start_replay(&from, sound, &folder, seconds)))
        });
    }

    fn set_stream(&mut self, on: bool) {
        let bitrate = number(&self.settings(), "streamBitrate", 100..=100_000);
        self.set_going(Kind::Stream, on, |pill| {
            let (from, sound) = (pill.screen()?, pill.choices.sound);
            Some(Box::new(move || {
                // (the user asked for it: a locked keyring may ask them to unlock it)
                let address = keyring::read(SECRET.0, SECRET.1, UNLOCKS);
                let address = address.filter(|address| is_address(address)).ok_or_else(String::new)?;
                recorder::start_stream(&from, sound, &address, bitrate)
            }))
        });
    }

    /// The replay buffer or the stream: `start` is made ready here, and run beside.
    fn set_going(&mut self, kind: Kind, on: bool, start: impl FnOnce(&Self) -> Option<Start>) {
        if self.busy.contains(&kind) || on == self.going.contains_key(&kind) {
            return;
        }
        if on {
            let Some(start) = start(self) else { return };
            self.busy.insert(kind);
            self.work.start(move || Done::Began(kind, start()));
        } else {
            self.going.remove(&kind);
            self.busy.insert(kind);
            self.work.start(move || {
                recorder::stop(kind);
                Done::Began(kind, Ok(None))
            });
        }
    }

    fn save(&self) {
        let failed = self.t("the_replay_couldn_t_be_saved");
        if !self.going.contains_key(&Kind::Replay) {
            return notice::tell("video-x-generic", false, &failed, &self.t("the_replay_buffer_isn_t_on"));
        }
        let (saved, offers) = (self.t("replay_saved"), self.offers("open"));
        thread::spawn(move || match recorder::save_replay() {
            Ok(file) => offer("video-x-generic", &saved, &file, &offers),
            Err(e) => notice::tell("dialog-error", true, &failed, &e),
        });
    }

    /// A capture's buttons: `first` ("open" or "edit"), and its folder.
    fn offers(&self, first: &'static str) -> Vec<(&'static str, String)> {
        vec![(first, self.t(first)), ("folder", self.t("open_folder"))]
    }

    // ── the stream's address ──

    fn look_for_address(&self) {
        self.work.start(|| Done::Address(keyring::has(SECRET.0, SECRET.1) == Some(true), None));
    }

    /// Empty: the one there is goes.
    fn keep_address(&mut self, service: Service, key: &str) {
        let address = format!("{}{key}", service.address());
        if !key.is_empty() && !is_address(&address) {
            self.said = Some("that_isn_t_an_rtmp_address");
            return;
        }
        let gone = key.is_empty();
        self.work.start(move || {
            let (service, account) = SECRET;
            let kept = if gone {
                keyring::clear(service, account, UNLOCKS)
            } else {
                keyring::store(service, account, "ostrobar: the stream address", &address, UNLOCKS)
            };
            match kept {
                Ok(()) => Done::Address(!gone, gone.then_some("the_streaming_address_is_gone")),
                Err(_) => {
                    let has = keyring::has(service, account) == Some(true);
                    Done::Address(has, Some("the_secret_service_didn_t_take"))
                }
            }
        });
    }

    // ── as time goes ──

    fn look_around(&mut self, bar: &Bar) -> io::Result<bool> {
        while let Some(done) = self.work.take() {
            self.take(bar, done)?;
        }
        let now = now();
        if self.count.as_ref().is_some_and(|count| count.next <= now) {
            self.count_on(bar)?;
        }
        if !self.going.is_empty() && !self.looking && self.looks <= now {
            self.looking = true;
            let kinds: Vec<_> = self.going.keys().copied().collect();
            self.work
                .start(move || Done::Looked(kinds.into_iter().map(|kind| (kind, kind.is_on())).collect()));
        }
        Ok(true)
    }

    /// The next number; after the last the recording.
    fn count_on(&mut self, bar: &Bar) -> io::Result<()> {
        let Some(count) = &mut self.count else { return Ok(()) };
        count.left -= 1;
        count.next += SECOND;
        if count.left > 0 {
            let text = count.left.to_string();
            return bar.send(&FromPill::Large { spoken: text.clone(), text });
        }
        bar.send(&FromPill::Large { text: String::new(), spoken: String::new() })?;
        if let Some(count) = self.count.take() {
            self.begin(count.ready, GONE);
        }
        Ok(())
    }

    fn begin(&self, ready: Ready, wait: Duration) {
        self.work.start(move || {
            thread::sleep(wait);
            Done::Began(Kind::Recording, ready.start().map(Some))
        });
    }

    fn take(&mut self, bar: &Bar, done: Done) -> io::Result<()> {
        match done {
            Done::Shot(Ok(None)) => {}
            Done::Shot(Ok(Some(file))) => {
                self.last = Some(file.clone());
                file::keep(&self.folder.join("last.json"), &self.last);
                let saved = self.t("screenshot_saved");
                let mut offers = self.offers("edit");
                offers.retain(|(what, _)| *what != "edit" || ostrobar_pill::is_installed("satty"));
                thread::spawn(move || offer(&file.to_string_lossy(), &saved, &file, &offers));
            }
            Done::Shot(Err(e)) => self.failed("the_screenshot_failed", &e),
            Done::Picked(Ok(Some(ready))) => {
                let count = number(&self.settings(), "countIn", 0..=60);
                if count == 0 {
                    self.begin(ready, Duration::ZERO);
                } else {
                    self.count = Some(Count { left: count, next: now() + SECOND, ready });
                    let spoken =
                        self.words.t("recording_starts_in_seconds", &[("count", (count as f64).into())]);
                    bar.send(&FromPill::Large { text: count.to_string(), spoken })?;
                }
            }
            Done::Picked(picked) => {
                self.busy.remove(&Kind::Recording);
                picked.err().into_iter().for_each(|e| self.failed("the_recording_failed", &e));
            }
            Done::Began(kind, began) => {
                self.busy.remove(&kind);
                match began {
                    Ok(Some(going)) => {
                        self.going.insert(kind, going);
                        self.looks = now() + LOOKS / 2;
                        self.say(bar, started(kind))?;
                    }
                    Ok(None) => self.say(bar, ended(kind))?,
                    Err(e) => self.failed(fails(kind), &e),
                }
            }
            Done::Ended(written) => {
                self.busy.remove(&Kind::Recording);
                match written {
                    Ok(file) => {
                        let (saved, offers) = (self.t("recording_saved"), self.offers("open"));
                        thread::spawn(move || offer("video-x-generic", &saved, &file, &offers));
                    }
                    Err(e) => self.failed("the_recording_failed", &e),
                }
            }
            Done::Looked(all) => {
                self.looking = false;
                self.looks = now() + LOOKS;
                for kind in all.into_iter().filter_map(|(kind, is)| (!is).then_some(kind)) {
                    // (none: it was stopped meanwhile)
                    let Some(going) = self.going.remove(&kind) else { continue };
                    if kind == Kind::Recording {
                        // (what it has written may be whole)
                        self.work.start(move || Done::Ended(recorder::stop_recording(&going)));
                    } else {
                        self.say(bar, ended(kind))?;
                        self.work.start(move || Done::Began(kind, Err(recorder::ended(kind, &going))));
                    }
                }
            }
            Done::Address(has, said) => {
                self.can_stream = has;
                if said.is_some() || self.asks.is_some() && has {
                    self.asks = None;
                }
                self.said = said.or(self.said.filter(|_| self.asks.is_some()));
            }
        }
        Ok(())
    }

    /// `why`: the recorder's own words; none: the stream has no address.
    fn failed(&self, title: &str, why: &str) {
        let unset = self.t("not_set_up_yet");
        let why = if why.is_empty() && title == fails(Kind::Stream) { &unset } else { why };
        notice::tell("dialog-error", true, &self.t(title), why);
    }

    /// To a screen reader; the tab shows it.
    fn say(&self, bar: &Bar, key: &str) -> io::Result<()> {
        if key.is_empty() {
            return Ok(());
        }
        bar.send(&FromPill::Large { text: String::new(), spoken: self.t(key) })
    }

    fn show(&self, bar: &Bar) -> io::Result<()> {
        let now = now();
        let since = |kind| self.going.get(&kind).map(|going: &Going| ((now - going.started) / SECOND).max(0));
        for (instance, settings) in &self.instances {
            let shown = Shown {
                words: &self.words,
                counting: self.count.as_ref().map(|count| count.left),
                recording: since(Kind::Recording),
                streaming: since(Kind::Stream),
                replaying: self.going.contains_key(&Kind::Replay),
                // (one of ours through the picker is there too)
                shared: self.shared.is()
                    && !self.going.values().any(|going| going.portal)
                    && self.busy.is_empty(),
                sound: self.choices.sound,
                count_in: number(settings, "countIn", 0..=60),
                replay_seconds: number(settings, "replaySeconds", 5..=3_600),
                can_stream: self.can_stream,
                asks: self.asks,
                said: self.said,
                without_bar: self.without_bar,
                without_notices: self.without_notices,
                last: self.last.as_deref().filter(|last| !self.open.is_empty() && last.is_file()),
                takers: &self.takers,
            };
            for (part, view) in [(Part::Tab, shown.tab()), (Part::Peek, shown.card())] {
                bar.send(&FromPill::Show { place: Place::of(instance.clone()), part, view })?;
            }
        }
        Ok(())
    }
}

type Start = Box<dyn FnOnce() -> Result<Option<Going>, String> + Send>;

fn started(kind: Kind) -> &'static str {
    match kind {
        Kind::Recording => "recording_started",
        Kind::Replay => "replay_buffer_on",
        Kind::Stream => "live",
    }
}

/// (A recording that's ended has a notification.)
fn ended(kind: Kind) -> &'static str {
    match kind {
        Kind::Recording => "",
        Kind::Replay => "replay_buffer_off",
        Kind::Stream => "stream_ended",
    }
}

fn fails(kind: Kind) -> &'static str {
    match kind {
        Kind::Recording => "the_recording_failed",
        Kind::Replay => "the_replay_couldn_t_be_saved",
        Kind::Stream => "the_stream_couldn_t_start",
    }
}

fn name(file: &Path) -> String {
    file.file_name().unwrap_or_default().to_string_lossy().into()
}

/// rtmp(s)://server/app/key
fn is_address(address: &str) -> bool {
    let rest = ["rtmp://", "rtmps://"].iter().find_map(|start| address.strip_prefix(start));
    let parts = rest.and_then(|rest| rest.split_once('/'));
    parts.is_some_and(|(server, key)| !server.is_empty() && !key.trim_matches('/').is_empty())
        && !address.contains(char::is_whitespace)
}

/// Says that it's saved, and does what's chosen there. It waits for that.
fn offer(icon: &str, title: &str, file: &Path, buttons: &[(&str, String)]) {
    let path = file.to_string_lossy();
    match notice::ask(icon, title, &name(file), buttons).as_deref() {
        Some("edit") => {
            let copies = ["--copy-command", "wl-copy", "--early-exit"];
            launch(&[&["satty", "--filename", &path, "--output-filename", &path], &copies[..]].concat());
        }
        Some("open") => launch(&["xdg-open", &path]),
        Some("folder") => launch(&["xdg-open", &file.parent().unwrap_or(file).to_string_lossy()]),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_can_be_streamed_to() {
        assert!(is_address("rtmp://live.twitch.tv/app/live_1") && is_address("rtmps://a:443/x/y"));
        assert!(
            ["", "rtmp://", "rtmp://a", "rtmp://a/", "https://a/b", "rtmp://a/b c"]
                .iter()
                .all(|a| !is_address(a))
        );
    }
}
