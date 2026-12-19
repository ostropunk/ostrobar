//! The notifications: the bell with its list, and popups for new ones. This is the desktop's notification server.

mod list;
mod mode;
mod note;
mod popups;
mod server;
mod streams;
mod view;
mod window;

use list::List;
use mode::{Back, Rules};
use ostrobar_pill::{Bar, Clock, Next, Settings, Shelf, Words, file, now, number, web, words};
use ostrobar_protocol::{
    message::{FromPill, Parcel, Place, PointerButton, Popup, Receiver, Surroundings, ToPill, Value},
    view::Part,
};
use popups::Popping;
use serde_json::json;
use server::{Event, Say, Server};
use std::{
    collections::{BTreeMap, BTreeSet},
    io,
    path::PathBuf,
};
use streams::Stream;
use view::{Bell, Look, Shown};

const RECEIVER: &str = "notification.dnd";
const QUIET: &str = "do-not-disturb";
/// What other pills are asked: whether they show one themselves.
const NOTICE: &str = "notice";
/// Why one was closed, as its app is told: its time passed, the user did it, the app did.
const PASSED: u32 = 1;
const BY_USER: u32 = 2;
const BY_APP: u32 = 3;

struct Pill {
    surroundings: Surroundings,
    words: Words,
    clock: Clock,
    instances: BTreeSet<String>,
    seconds: f64,
    announce: bool,
    streams: Vec<Stream>,
    server: Server,
    /// The program that gets them instead.
    other: Option<String>,
    list: List,
    popping: Popping,
    /// What the bar's mode lets through.
    rules: Rules,
    /// Do not disturb.
    quiet: bool,
    file: PathBuf,
    /// The one being answered, and where.
    replying: Option<(i64, Shown)>,
    /// Where its card is open.
    open: Vec<Place>,
    /// The groups of popups the bar has.
    groups: BTreeSet<String>,
    /// Those that others are asked about, by the question's number.
    asked: BTreeMap<u64, i64>,
    questions: u64,
}

fn main() -> io::Result<()> {
    let mut bar = Bar::connect();
    let waker = bar.waker()?;
    let mut pill: Option<Pill> = None;
    loop {
        match bar.next_by(pill.as_ref().and_then(Pill::next))? {
            Next::End => return Ok(()),
            Next::Time => {
                if let Some(pill) = &mut pill {
                    for event in pill.server.take() {
                        pill.happened(&bar, event)?;
                    }
                    pill.show(&bar)?;
                }
            }
            Next::Message(message) => match (&mut pill, *message) {
                (_, ToPill::Hello { instances, surroundings, state_dir, .. }) => {
                    let folder = PathBuf::from(state_dir);
                    let file = folder.join("quiet.json");
                    let mut new = Pill {
                        words: words(&surroundings),
                        clock: Clock::new(&surroundings, &Settings::new()),
                        rules: Rules::of(surroundings.mode.as_ref()),
                        surroundings,
                        instances: BTreeSet::new(),
                        seconds: 0.0,
                        announce: true,
                        streams: Vec::new(),
                        server: Server::start(waker.clone(), Shelf::new("notification")),
                        other: None,
                        list: List::read(&folder),
                        popping: Popping::default(),
                        quiet: file::read(&file),
                        file,
                        replying: None,
                        open: Vec::new(),
                        groups: BTreeSet::new(),
                        asked: BTreeMap::new(),
                        questions: 0,
                    };
                    new.set(&instances);
                    new.greet(&bar)?;
                    new.show(&bar)?;
                    pill = Some(new);
                }
                (Some(pill), message) => pill.hear(&bar, message)?,
                _ => {}
            },
        }
    }
}

/// The notification a part is of, by the part's id.
fn note_at(id: &str) -> Option<i64> {
    id.split(':').nth(1)?.parse().ok()
}

impl Pill {
    fn greet(&self, bar: &Bar) -> io::Result<()> {
        let quiet = Receiver {
            id: RECEIVER.into(),
            types: vec![QUIET.into()],
            questions: Vec::new(),
            label: self.words.t("do_not_disturb", &[]),
            icon: "bellOff".into(),
            shows: false,
        };
        bar.hello(&["toggle", "dnd", "setDnd", "dndState", "clear", "open", "reply"], vec![quiet])
    }

    fn set(&mut self, instances: &BTreeMap<String, Settings>) {
        self.instances = instances.keys().cloned().collect();
        // (there's one server: the first entry says how)
        if let Some(settings) = instances.values().next() {
            self.seconds = number(settings, "popupSeconds", 1..=3_600) as f64;
            self.announce = settings.get("announce").and_then(serde_json::Value::as_bool).unwrap_or(true);
            self.streams = streams::read(settings);
            self.clock = Clock::new(&self.surroundings, settings);
        }
    }

    /// When the times shown are others.
    fn next(&self) -> Option<i64> {
        let shown = !self.open.is_empty() || !self.groups.is_empty();
        shown.then(|| now() / 60_000 * 60_000 + 60_000)
    }

    fn hear(&mut self, bar: &Bar, message: ToPill) -> io::Result<()> {
        match message {
            ToPill::Settings { instances } => self.set(&instances),
            ToPill::Surroundings { surroundings } if surroundings != self.surroundings => {
                self.words = words(&surroundings);
                let before = std::mem::replace(&mut self.surroundings, surroundings);
                self.clock = Clock::new(&self.surroundings, &Settings::new());
                self.greet(bar)?;
                if before.mode != self.surroundings.mode {
                    self.rules = Rules::of(self.surroundings.mode.as_ref());
                    self.release(bar, &before.mode.map(|mode| mode.name).unwrap_or_default())?;
                }
            }
            // (the times are as old as when it was last shown)
            ToPill::Prepare { .. } => {}
            ToPill::Opened { place, .. } => {
                if !self.open.contains(&place) {
                    self.open.push(place);
                }
                self.list.hold(true);
            }
            ToPill::Closed { place, .. } => {
                self.open.retain(|one| *one != place);
                if self.open.is_empty() {
                    self.list.hold(false);
                    self.replying.take_if(|(_, at)| *at == Shown::List);
                }
            }
            ToPill::Click { button: PointerButton::Middle, .. } => self.set_quiet(!self.quiet),
            ToPill::PopupGone { id, .. } => {
                if let Ok(id) = id.parse() {
                    self.unpop(id);
                }
            }
            ToPill::Action { place, action, value } => self.act(bar, place, &action, value)?,
            ToPill::Key { action, at: Some(at), .. } if action == "notification.dismiss" => {
                note_at(&at).into_iter().for_each(|id| self.dismiss(id, BY_USER));
            }
            ToPill::Key { action, at: Some(at), .. } if action == "notification.link" => {
                let note = note_at(&at).and_then(|id| self.list.get(id));
                let link = note.and_then(|note| note.pieces.iter().find_map(|piece| piece.link.as_ref()));
                link.into_iter().for_each(|to| web::open(to));
            }
            ToPill::Answer { request, answer, last, .. } => {
                let id = if last { self.asked.remove(&request) } else { self.asked.get(&request).copied() };
                if answer == true {
                    id.into_iter().for_each(|id| self.list.leave_out(id));
                }
            }
            ToPill::Forget => {
                self.list.forget();
                let all: Vec<_> = self.list.all().filter(|n| !n.live.resident).map(|n| n.id).collect();
                all.into_iter().for_each(|id| self.dismiss(id, BY_USER));
            }
            ToPill::Call { request, command, args } => {
                let (ok, text) = self.told(bar, &command, args.first().map(String::as_str))?;
                bar.reply(request, ok, text)?;
            }
            ToPill::Parcel { request, parcel: Parcel { kind, data, .. }, .. } => {
                let on = match data.trim() {
                    "on" if kind == QUIET => Some(true),
                    "off" if kind == QUIET => Some(false),
                    _ => None,
                };
                on.into_iter().for_each(|on| self.set_quiet(on));
                let info = on.map(|_| self.words.t("do_not_disturb", &[]));
                let why = if on.is_none() { "on, off".into() } else { String::new() };
                bar.send(&FromPill::Receipt { request, info, why })?;
            }
            _ => return Ok(()),
        }
        self.show(bar)
    }

    fn told(&mut self, bar: &Bar, command: &str, with: Option<&str>) -> io::Result<(bool, String)> {
        let first = self.instances.first().cloned().unwrap_or_default();
        match command {
            "toggle" => {
                let message = match self.open.first() {
                    Some(place) => FromPill::Close { place: place.clone() },
                    None => FromPill::Open { place: Place::of(first), part: Part::Full },
                };
                bar.send(&message)?;
            }
            "dnd" => self.set_quiet(!self.quiet),
            "setDnd" => match with {
                Some("true" | "on") => self.set_quiet(true),
                Some("false" | "off") => self.set_quiet(false),
                _ => return Ok((false, "setDnd true|false".into())),
            },
            "dndState" => {}
            "clear" => self.clear(),
            "open" => {
                let newest = self.at_hand().next().map(|note| note.id);
                newest.into_iter().for_each(|id| self.activate(id));
            }
            "reply" => {
                let can = self.at_hand().find(|note| note.live.reply.is_some() || note.pastes());
                if let Some(id) = can.map(|note| note.id) {
                    let at = if self.popping.is_shown(id) { Shown::Popup } else { Shown::List };
                    self.answer(bar, id, at, Place::of(first))?;
                }
            }
            _ => return Ok((false, format!("no \"{command}\""))),
        }
        let state = matches!(command, "dnd" | "setDnd" | "dndState");
        Ok((true, if state { if self.quiet { "on" } else { "off" }.into() } else { String::new() }))
    }

    /// What a command is about, the newest first.
    fn at_hand(&self) -> impl Iterator<Item = &note::Note> {
        self.list.at_hand(|id| self.popping.is_shown(id))
    }

    fn happened(&mut self, bar: &Bar, event: Event) -> io::Result<()> {
        match event {
            Event::Other(other) => self.other = other,
            Event::Closed(id) => self.dismiss(id, BY_APP),
            Event::Came(note) => {
                let (id, pops) = (note.id, !self.quiet || note.is_critical());
                let said = self.look().said(&note);
                let (transient, stream) = (note.live.transient, streams::of(&self.streams, &note));
                let new = self.list.get(id).is_none();
                // (who it's from, and its app's name: not what it says)
                let data = json!({ "entry": note.entry, "app": note.app, "title": note.title });
                if self.list.add(*note).is_some() {
                    return Ok(());
                }
                self.questions += 1;
                self.asked.insert(self.questions, id);
                bar.send(&FromPill::Ask { request: self.questions, question: NOTICE.into(), data })?;
                if new && self.announce {
                    for place in &self.open {
                        bar.send(&FromPill::Announce { place: place.clone(), text: said.clone() })?;
                    }
                }
                let back = self.list.get(id).map(|note| self.rules.keeps(note, &stream)).unwrap_or_default();
                if back != Back::No {
                    self.list.hold_back(id, back);
                    return Ok(());
                }
                if pops && let Some(note) = self.list.get(id) {
                    self.popping.add(note, stream);
                } else if transient {
                    self.dismiss(id, PASSED);
                }
            }
        }
        Ok(())
    }

    /// The mode has ended, or another has begun: what it kept back comes, the newest as popups.
    fn release(&mut self, bar: &Bar, mode: &str) -> io::Result<()> {
        let back = self.list.release();
        if back.is_empty() {
            return Ok(());
        }
        let came = [("count", back.len().into()), ("mode", mode.into())];
        let text = self.words.t("notifications_came_during", &came);
        for place in self.instances.iter().filter(|_| self.announce).map(|i| Place::of(i.clone())) {
            bar.send(&FromPill::Announce { place, text: text.clone() })?;
        }
        let mut shown: Vec<(i64, String)> = Vec::new();
        for note in back.iter().filter_map(|id| self.list.get(*id)).filter(|_| !self.quiet) {
            let stream = streams::of(&self.streams, note);
            let taken = shown.iter().filter(|(_, its)| *its == stream).count();
            if taken < self.popping.room(&stream) && !self.popping.is_shown(note.id) {
                shown.push((note.id, stream));
            }
        }
        for (id, stream) in shown.into_iter().rev() {
            if let Some(note) = self.list.get(id) {
                self.popping.add(note, stream);
            }
        }
        Ok(())
    }

    fn act(&mut self, bar: &Bar, place: Place, action: &str, value: Option<Value>) -> io::Result<()> {
        let mut parts = action.split(':');
        let (what, id) = (parts.next().unwrap_or_default(), parts.next().and_then(|id| id.parse().ok()));
        let which = parts.next().and_then(|which| which.parse::<usize>().ok());
        match (what, id) {
            ("dnd", _) => self.set_quiet(!self.quiet),
            ("clear", _) => self.clear(),
            ("more", _) => bar.send(&FromPill::Open { place, part: Part::Full })?,
            ("cancel", _) => self.replying = None,
            ("open", Some(id)) => self.activate(id),
            ("dismiss", Some(id)) => self.dismiss(id, BY_USER),
            ("reply", Some(id)) => self.answer(bar, id, Shown::List, place)?,
            ("answer", Some(id)) => self.answer(bar, id, Shown::Popup, place)?,
            ("send", Some(id)) => {
                if let Some(Value::Text(text)) = value {
                    self.send(id, text);
                }
            }
            ("use", Some(id)) => {
                let its = self.list.get(id).and_then(|note| note.live.actions.get(which?));
                if let Some((name, _)) = its.cloned() {
                    self.server.say(Say::Action(id, name));
                    self.done(id);
                }
            }
            ("link", Some(id)) => {
                let link = self.list.get(id).and_then(|note| note.pieces.get(which?)?.link.as_ref());
                link.into_iter().for_each(|to| web::open(to));
            }
            _ => {}
        }
        Ok(())
    }

    /// Opens what it's about: its app does that, and its window is gone to.
    fn activate(&mut self, id: i64) {
        let Some(note) = self.list.get(id) else { return };
        if note.default_action() {
            self.server.say(Say::Action(id, "default".into()));
        }
        window::focus(note);
        self.done(id);
    }

    /// A field to write an answer in. In the list, the card stays open then.
    fn answer(&mut self, bar: &Bar, id: i64, at: Shown, place: Place) -> io::Result<()> {
        self.replying = Some((id, at));
        self.show(bar)?;
        if at == Shown::List { bar.send(&FromPill::Open { place, part: Part::Full }) } else { Ok(()) }
    }

    fn send(&mut self, id: i64, text: String) {
        let Some(note) = self.list.get(id).filter(|_| !text.trim().is_empty()) else { return };
        if note.live.reply.is_some() {
            self.server.say(Say::Reply(id, note.live.sender.clone(), text));
        } else {
            self.server.say(Say::Action(id, "default".into()));
            window::paste(note, text);
        }
        self.replying = None;
        self.done(id);
    }

    /// The user has used it.
    fn done(&mut self, id: i64) {
        if self.list.get(id).is_some_and(|note| note.live.resident) {
            self.popping.remove(id);
        } else {
            self.dismiss(id, BY_USER);
        }
    }

    fn dismiss(&mut self, id: i64, why: u32) {
        self.popping.remove(id);
        self.replying.take_if(|(replying, _)| *replying == id);
        for note in self.list.remove(id) {
            // (one from before a restart has no app to tell)
            if note.id > 0 {
                self.server.say(Say::Closed(note.id, why));
            }
        }
    }

    /// Its popup goes. One that isn't to be kept goes with it.
    fn unpop(&mut self, id: i64) {
        if self.popping.remove(id) && self.list.get(id).is_some_and(|note| note.live.transient) {
            self.dismiss(id, PASSED);
        }
    }

    fn drop_popups(&mut self) {
        self.popping.clear();
        let gone: Vec<_> = self.list.all().filter(|n| n.live.transient).map(|n| n.id).collect();
        gone.into_iter().for_each(|id| self.dismiss(id, PASSED));
    }

    /// One whose app wants it to stay does.
    fn clear(&mut self) {
        self.popping.clear();
        let all: Vec<_> = self.list.all().filter(|n| !n.live.resident).map(|n| n.id).collect();
        all.into_iter().for_each(|id| self.dismiss(id, BY_USER));
    }

    fn set_quiet(&mut self, quiet: bool) {
        self.quiet = quiet;
        file::keep(&self.file, &quiet);
        if quiet {
            self.drop_popups();
        }
    }

    fn look(&self) -> Look<'_> {
        Look { words: &self.words, clock: &self.clock }
    }

    fn show(&mut self, bar: &Bar) -> io::Result<()> {
        let look = self.look();
        let bell = Bell {
            count: self.list.all().count(),
            held: self.list.held(),
            quiet: self.quiet,
            other: self.other.as_deref(),
        };
        let replying = |at| self.replying.filter(|(_, its)| *its == at).map(|(id, _)| id);
        let (tab, card) = (look.tab(&bell), look.card(&bell, &self.list.shown(), replying(Shown::List)));
        for instance in &self.instances {
            for (part, view) in [(Part::Tab, &tab), (Part::Peek, &card)] {
                bar.send(&FromPill::Show { place: Place::of(instance.clone()), part, view: view.clone() })?;
            }
        }
        let Some(first) = self.instances.first() else { return Ok(()) };
        let mut groups = BTreeSet::new();
        for stream in &self.streams {
            let popup = |id: i64| {
                let note = self.list.get(id)?;
                let answered = replying(Shown::Popup) == Some(id);
                let stays = note.is_critical() || answered;
                Some(Popup {
                    id: id.to_string(),
                    view: look.popup(note, answered),
                    seconds: (!stays).then_some(self.seconds),
                    urgent: note.is_critical(),
                    silent: !self.announce,
                })
            };
            let popups: Vec<_> = self.popping.shown(&stream.name).filter_map(popup).collect();
            // (nothing, when there was nothing)
            if popups.is_empty() && !self.groups.contains(&stream.name) {
                continue;
            }
            if !popups.is_empty() {
                groups.insert(stream.name.clone());
            }
            bar.send(&FromPill::Popups {
                place: Place::of(first.clone()),
                group: stream.name.clone(),
                spot: stream.spot.clone(),
                over: stream.over,
                captured: stream.captured,
                popups,
                more: look.more(self.popping.waiting(&stream.name)),
            })?;
        }
        self.groups = groups;
        Ok(())
    }
}
