//! The notification pill: the bell with its list, and popups for new notifications. It is the desktop's
//! notification server.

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
use ostrobar_pill::{
    Bar, Clock, Program, RuntimeFolder, SentViews, Settings, Start, Texts, file, is_on, load_texts, now,
    number_setting, run, web,
};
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
    process::ExitCode,
};
use streams::Stream;
use view::{Bell, Look, Shown};

const RECEIVER: &str = "notification.dnd";
const QUIET: &str = "do-not-disturb";
/// The question to other pills about whether they show a notification themselves.
const NOTICE: &str = "notice";
/// The reasons for closing a notification, with the numbers that the desktop's notification standard gives
/// them.
const PASSED: u32 = 1;
const BY_USER: u32 = 2;
const BY_APP: u32 = 3;

struct Pill {
    surroundings: Surroundings,
    words: Texts,
    clock: Clock,
    instances: BTreeSet<String>,
    seconds: f64,
    announce: bool,
    streams: Vec<Stream>,
    server: Server,
    /// The name of another program that gets the notifications instead of this pill.
    other: Option<String>,
    list: List,
    popping: Popping,
    /// What the bar's mode lets through.
    rules: Rules,
    /// Do not disturb is on, so only critical notifications become popups.
    quiet: bool,
    file: PathBuf,
    /// The notification that the user is answering, and where the field for it is.
    replying: Option<(i64, Shown)>,
    /// The places where the card is open.
    open: Vec<Place>,
    /// The groups of popups that the bar shows now.
    groups: BTreeSet<String>,
    /// What a screen reader has already said in the open card about a notification, by its number. Its popup
    /// is then silent, which may come only when the card has closed.
    told: BTreeMap<i64, String>,
    /// The notifications that other pills have been asked about, by the number of the question.
    asked: BTreeMap<u64, i64>,
    questions: u64,
    sent: SentViews,
}

fn main() -> ExitCode {
    run::<Pill>()
}

/// Returns the number of the notification that an element belongs to. It is a part of the element's id.
fn note_at(id: &str) -> Option<i64> {
    id.split(':').nth(1)?.parse().ok()
}

impl Program for Pill {
    fn start(bar: &Bar, Start { instances, surroundings, folder, waker }: Start) -> io::Result<Self> {
        let file = folder.join("quiet.json");
        let mut pill = Self {
            words: load_texts(&surroundings),
            clock: Clock::new(&surroundings, &Settings::new()),
            rules: Rules::of(surroundings.mode.as_ref()),
            surroundings,
            instances: BTreeSet::new(),
            seconds: 0.0,
            announce: true,
            streams: Vec::new(),
            server: Server::start(waker, RuntimeFolder::new("notification")),
            other: None,
            list: List::read(&folder),
            popping: Popping::default(),
            quiet: file::read(&file),
            file,
            replying: None,
            open: Vec::new(),
            groups: BTreeSet::new(),
            told: BTreeMap::new(),
            asked: BTreeMap::new(),
            questions: 0,
            sent: SentViews::default(),
        };
        pill.set(&instances);
        pill.greet(bar)?;
        Ok(pill)
    }

    fn handle_message(&mut self, bar: &Bar, message: ToPill) -> io::Result<()> {
        match message {
            ToPill::Settings { instances } => self.set(&instances),
            ToPill::Surroundings { surroundings } if surroundings != self.surroundings => {
                self.words = load_texts(&surroundings);
                let before = std::mem::replace(&mut self.surroundings, surroundings);
                self.clock = Clock::new(&self.surroundings, &Settings::new());
                self.greet(bar)?;
                if before.mode != self.surroundings.mode {
                    self.rules = Rules::of(self.surroundings.mode.as_ref());
                    self.release(bar, &before.mode.map(|mode| mode.name).unwrap_or_default())?;
                }
            }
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
            ToPill::Action { place, action, value } => {
                // The bar has already changed the chip that was clicked, so the card is sent again.
                self.sent.forget(Part::Peek);
                self.act(bar, place, &action, value)?;
            }
            ToPill::Key { action, at: Some(at), .. } if action == "notification.dismiss" => {
                note_at(&at).into_iter().for_each(|id| self.dismiss(id, BY_USER));
            }
            ToPill::Key { action, at: Some(at), .. } if action == "notification.link" => {
                let note = note_at(&at).and_then(|id| self.list.get(id));
                let link = note.and_then(|note| note.pieces.iter().find_map(|piece| piece.link.as_ref()));
                link.into_iter().for_each(|to| web::open_in_browser(to));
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
            _ => {}
        }
        Ok(())
    }

    fn update(&mut self, bar: &Bar) -> io::Result<()> {
        for event in self.server.take() {
            self.happened(bar, event)?;
        }
        self.show(bar)
    }

    /// The card and the popups say how old a notification is, so they are updated every minute while they are
    /// shown.
    fn next_wake(&self) -> Option<i64> {
        let shown = !self.open.is_empty() || !self.groups.is_empty();
        shown.then(|| now() / 60_000 * 60_000 + 60_000)
    }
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
        self.sent.retain_entries(instances);
        // There is only one notification server, so the first entry's settings are used.
        if let Some(settings) = instances.values().next() {
            self.seconds = number_setting(settings, "popupSeconds", 1..=3_600) as f64;
            self.announce = is_on(settings, "announce");
            self.streams = streams::read(settings);
            self.clock = Clock::new(&self.surroundings, settings);
        }
    }

    fn told(&mut self, bar: &Bar, command: &str, with: Option<&str>) -> io::Result<(bool, String)> {
        match command {
            "toggle" => {
                bar.toggle(self.open.first(), self.instances.first())?;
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
                    let first = self.instances.first().cloned().unwrap_or_default();
                    let at = if self.popping.is_shown(id) { Shown::Popup } else { Shown::List };
                    self.answer(bar, id, at, Place::of(first))?;
                }
            }
            _ => return Ok((false, format!("no \"{command}\""))),
        }
        let state = matches!(command, "dnd" | "setDnd" | "dndState");
        Ok((true, if state { if self.quiet { "on" } else { "off" }.into() } else { String::new() }))
    }

    /// Returns the notifications that a command can be about, with the newest first.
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
                // Other pills are told who the notification is from and the name of its app, but not what it
                // says.
                let data = json!({ "entry": note.entry, "app": note.app, "title": note.title });
                if self.list.add(*note).is_some() {
                    return Ok(());
                }
                self.questions += 1;
                self.asked.insert(self.questions, id);
                bar.send(&FromPill::Ask { request: self.questions, question: NOTICE.into(), data })?;
                let back = self.list.get(id).map(|note| self.rules.keeps(note, &stream)).unwrap_or_default();
                if back != Back::No {
                    self.list.hold_back(id, back);
                    return Ok(());
                }
                if pops && let Some(note) = self.list.get(id) {
                    self.popping.add(note, stream);
                    if new
                        && self.announce
                        && let Some(place) = self.open.first().cloned()
                    {
                        self.told.insert(id, said.clone());
                        bar.send(&FromPill::Announce { place, text: said })?;
                    }
                } else if transient {
                    self.dismiss(id, PASSED);
                }
            }
        }
        Ok(())
    }

    /// Shows what the last mode kept back, because it has ended or another has begun. The newest
    /// notifications become popups.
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
        for id in back.into_iter().filter(|_| !self.quiet) {
            let Some(note) = self.list.get(id).filter(|_| !self.popping.is_shown(id)) else { continue };
            let stream = streams::of(&self.streams, note);
            let taken = shown.iter().filter(|(_, its)| *its == stream).count();
            if taken < self.popping.room(&stream) {
                shown.push((id, stream));
            } else {
                self.popping.leave(note, stream);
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
            ("clear", _) => {
                self.clear();
                // The rows stay in the open card, so it doesn't say that there are none.
                if self.list.all().next().is_none() {
                    self.show(bar)?;
                    let text = self.words.t("no_notifications", &[]);
                    bar.send(&FromPill::Announce { place, text })?;
                }
            }
            ("more", _) => bar.open(place, Part::Full)?,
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
                link.into_iter().for_each(|to| web::open_in_browser(to));
            }
            _ => {}
        }
        Ok(())
    }

    /// Opens what the notification is about. Its app is told that it was clicked, and the app's window gets
    /// the focus.
    fn activate(&mut self, id: i64) {
        let Some(note) = self.list.get(id) else { return };
        if note.default_action() {
            self.server.say(Say::Action(id, "default".into()));
        }
        window::focus(note);
        self.done(id);
    }

    /// Shows a field where the user can write an answer. If it is in the list, the full card opens and stays
    /// open.
    fn answer(&mut self, bar: &Bar, id: i64, at: Shown, place: Place) -> io::Result<()> {
        self.replying = Some((id, at));
        self.show(bar)?;
        if at == Shown::List { bar.open(place, Part::Full) } else { Ok(()) }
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

    /// Called when the user has used a notification. It is removed, unless its app wants it to stay. In that
    /// case only the popup is removed.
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
        self.told.remove(&id);
        for note in self.list.remove(id) {
            // A notification from before a restart has no app that can be told.
            if note.id > 0 {
                self.server.say(Say::Closed(note.id, why));
            }
        }
    }

    /// Removes the popup of a notification. If the notification shouldn't be kept after that, it is removed
    /// too.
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

    /// Removes all notifications, except those that their apps want to stay.
    fn clear(&mut self) {
        self.popping.clear();
        let all: Vec<_> = self.list.all().filter(|n| !n.live.resident).map(|n| n.id).collect();
        all.into_iter().for_each(|id| self.dismiss(id, BY_USER));
    }

    fn set_quiet(&mut self, quiet: bool) {
        self.quiet = quiet;
        file::save(&self.file, &quiet);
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
            let views = [(Part::Tab, tab.clone()), (Part::Peek, card.clone())];
            self.sent.show(bar, &Place::of(instance.clone()), views)?;
        }
        let look = self.look();
        let Some(first) = self.instances.first() else { return Ok(()) };
        let mut groups = BTreeSet::new();
        for stream in &self.streams {
            let popup = |id: i64| {
                let note = self.list.get(id)?;
                let answered = replying(Shown::Popup) == Some(id);
                let stays = note.is_critical() || answered;
                let view = look.popup(note, answered);
                let told = self.told.get(&id) == Some(&view.name);
                Some(Popup {
                    id: id.to_string(),
                    view,
                    seconds: (!stays).then_some(self.seconds),
                    urgent: note.is_critical(),
                    silent: !self.announce || told,
                })
            };
            let popups: Vec<_> = self.popping.shown(&stream.name).filter_map(popup).collect();
            // If the group was already empty, there is nothing to tell the bar.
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
                more: look.more(self.popping.more(&stream.name)),
            })?;
        }
        self.groups = groups;
        Ok(())
    }
}
