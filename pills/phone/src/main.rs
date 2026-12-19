//! The phone, through KDE Connect: its battery on the bar; in the card what can be done with it, and its SMS.

mod connect;
mod share;
mod sms;
mod view;

use connect::{Ask, Phone, ask, look};
use ostrobar_pill::{Bar, Clock, Next, Settings, Shelf, Words, Work, launch, notice, now, words};
use ostrobar_protocol::{
    message::{FromPill, Parcel, ParcelState, Place, Surroundings, ToPill, Value},
    view::Part,
};
use sms::{Message, To};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    io,
    path::PathBuf,
};
use view::{At, Draft, Shown};

/// How often it's looked at, in ms: while it's seen; and while it isn't, for those who may send it something.
const SEEN: i64 = 20_000;
const UNSEEN: i64 = 300_000;
/// So long it has to answer when it's searched for.
const ANSWERS: i64 = 4_000;

/// What came of something that took a while.
enum Done {
    Looked(Phone),
    Threads(Result<Vec<Message>, String>),
    Thread(i64, Result<Vec<Message>, String>),
    /// A message, as it was written.
    Sent(To, Draft, Result<(), String>),
    Files(Vec<PathBuf>),
    /// What another pill sent.
    Given(u64, Parcel, Result<(), String>),
}

/// A conversation that's open.
struct Thread {
    id: i64,
    names: String,
    all: Vec<Message>,
    loading: bool,
}

struct Pill {
    surroundings: Surroundings,
    words: Words,
    instances: BTreeMap<String, Settings>,
    work: Work<Done>,
    shelf: Shelf,
    phone: Phone,
    looking: bool,
    /// Whether the bar has been told that it can be sent something.
    offered: bool,
    seen: bool,
    open: HashSet<Place>,
    /// When it's looked at next, and until when it's searched for.
    next: i64,
    searching: Option<i64>,
    threads: Vec<Message>,
    loading: bool,
    error: Option<String>,
    thread: Option<Thread>,
    /// The one that was open before.
    from: Option<i64>,
    /// A new one is being written.
    new: bool,
    draft: Draft,
    /// Those that were begun for others: a conversation's, or a new one.
    drafts: HashMap<Option<i64>, Draft>,
}

fn main() -> io::Result<()> {
    let mut bar = Bar::connect();
    let surroundings = Surroundings::default();
    let mut pill = Pill {
        words: words(&surroundings),
        surroundings,
        instances: BTreeMap::new(),
        work: Work::new(bar.waker()?),
        shelf: Shelf::new("phone"),
        phone: Phone::default(),
        looking: false,
        offered: false,
        seen: false,
        open: HashSet::new(),
        next: i64::MAX,
        searching: None,
        threads: Vec::new(),
        loading: false,
        error: None,
        thread: None,
        from: None,
        new: false,
        draft: Draft::default(),
        drafts: HashMap::new(),
    };
    loop {
        let changed = match bar.next_by(Some(pill.searching.unwrap_or(i64::MAX).min(pill.next)))? {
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
    /// Whether there's something else to show.
    fn hear(&mut self, bar: &Bar, message: ToPill) -> io::Result<bool> {
        match message {
            ToPill::Hello { instances, surroundings, .. } => {
                self.words = words(&surroundings);
                self.surroundings = surroundings;
                self.instances = instances;
                self.hello(bar)?;
                self.look();
            }
            ToPill::Settings { instances } => {
                self.instances = instances;
                self.look();
            }
            ToPill::Surroundings { surroundings } if surroundings != self.surroundings => {
                self.words = words(&surroundings);
                self.surroundings = surroundings;
                self.hello(bar)?;
            }
            ToPill::Seen { seen } => {
                self.seen = seen;
                if seen {
                    self.look();
                }
                return Ok(false);
            }
            ToPill::Opened { place, .. } => {
                let first = self.open.is_empty();
                self.open.insert(place);
                if first {
                    if !self.phone.reachable && !self.phone.id.is_empty() {
                        self.search();
                    } else {
                        self.look();
                    }
                    self.load_threads();
                }
            }
            ToPill::Closed { place, .. } => {
                self.open.remove(&place);
                if self.open.is_empty() {
                    self.leave();
                    self.from = None;
                    self.threads.clear();
                }
            }
            ToPill::Action { place, action, value } => return self.act(bar, &place, &action, value),
            ToPill::Call { request, command, .. } => match command.as_str() {
                "ring" => {
                    self.ask(Ask::Ring);
                    bar.reply(request, true, "")?;
                }
                "status" => {
                    bar.reply(request, true, self.said())?;
                    self.look();
                }
                _ => bar.reply(request, false, "")?,
            },
            ToPill::Parcel { request, parcel, .. } => {
                let asks = share::asks(&parcel, &self.shelf).filter(|_| self.phone.reachable);
                if let Some(what) = asks {
                    let phone = self.phone.id.clone();
                    self.work.start(move || Done::Given(request, parcel, ask(&phone, &what)));
                } else {
                    bar.send(&FromPill::Receipt { request, info: None, why: String::new() })?;
                }
                return Ok(false);
            }
            // (what it has got is its own)
            ToPill::ParcelState { request, .. } => {
                bar.send(&FromPill::ParcelState { request, state: ParcelState::Unknown })?;
                return Ok(false);
            }
            _ => return Ok(false),
        }
        Ok(true)
    }

    fn act(&mut self, bar: &Bar, place: &Place, action: &str, value: Option<Value>) -> io::Result<bool> {
        let typed = if let Some(Value::Text(text)) = value { text } else { String::new() };
        match action {
            "ring" => self.ask(Ask::Ring),
            "clipboard" => self.ask(Ask::Clipboard),
            "search" => self.search(),
            "app" => {
                launch(&["kdeconnect-app"]);
                bar.send(&FromPill::Close { place: place.clone() })?;
            }
            "files" => {
                let title = self.words.t("send_to_the_phone", &[]);
                self.work.start(move || Done::Files(ostrobar_bus::files::choose(&title)));
                bar.send(&FromPill::Close { place: place.clone() })?;
            }
            "new" => {
                self.leave();
                self.new = true;
                self.write_for(None);
                return self.write_at(bar, place);
            }
            "back" => self.leave(),
            // (as it's typed: the bar shows it by itself)
            "text" => {
                self.draft.text = typed;
                return Ok(false);
            }
            "number" => {
                self.draft.number = typed;
                return Ok(false);
            }
            "send" => {
                self.send();
                if self.thread.is_some() {
                    return self.write_at(bar, place);
                }
            }
            _ => {
                let id = action.strip_prefix("thread:").and_then(|id| id.parse::<i64>().ok());
                let Some(one) = id.and_then(|id| self.threads.iter().find(|one| one.thread == id)) else {
                    return Ok(false);
                };
                let (id, names) = (one.thread, one.names.join(", "));
                self.thread = Some(Thread { id, names, all: Vec::new(), loading: false });
                self.write_for(Some(id));
                self.load_thread();
                return self.write_at(bar, place);
            }
        }
        Ok(true)
    }

    /// There's a field to write in now: the keyboard goes there.
    fn write_at(&self, bar: &Bar, place: &Place) -> io::Result<bool> {
        self.show(bar)?;
        bar.send(&FromPill::Open { place: place.clone(), part: Part::Full })?;
        Ok(false)
    }

    /// The commands, and what others may send: only while it can be reached.
    fn hello(&mut self, bar: &Bar) -> io::Result<()> {
        self.offered = self.phone.reachable;
        let receivers = self.offered.then(|| share::receiver(self.words.t("phone", &[])));
        bar.hello(&["ring", "status"], receivers.into_iter().collect())
    }

    /// For `phone status`.
    fn said(&self) -> String {
        let phone = &self.phone;
        if phone.id.is_empty() {
            return "no phone".into();
        }
        let battery = phone.battery.map(|battery| format!(", {battery}%")).unwrap_or_default();
        let charging = if phone.charging { " charging" } else { "" };
        format!("{}: {}{battery}{charging}", phone.name, if phone.reachable { "reachable" } else { "away" })
    }

    fn look(&mut self) {
        self.next = now() + if self.seen { SEEN } else { UNSEEN };
        if self.looking {
            return;
        }
        self.looking = true;
        // (the first entry's: there's one phone)
        let first = self.instances.values().next();
        let wanted = first.and_then(|settings| settings.get("device")?.as_str()).unwrap_or_default();
        let wanted = wanted.to_owned();
        self.work.start(move || Done::Looked(look(&wanted)));
    }

    fn search(&mut self) {
        self.searching = Some(now() + ANSWERS);
        std::thread::spawn(|| connect::search().map_err(|e| eprintln!("searching: {e}")));
    }

    fn ask(&self, what: Ask) {
        let phone = self.phone.id.clone();
        if phone.is_empty() {
            return;
        }
        std::thread::spawn(move || {
            if let Err(e) = ask(&phone, &what) {
                eprintln!("the phone: {e}");
            }
        });
    }

    /// It's time, or something's done.
    fn look_around(&mut self, bar: &Bar) -> io::Result<bool> {
        let mut changed = false;
        while let Some(done) = self.work.take() {
            changed |= self.take(bar, done)?;
        }
        let now = now();
        if self.searching.is_some_and(|until| until <= now) {
            self.searching = None;
            self.look();
            changed = true;
        }
        if self.next <= now {
            self.look();
        }
        Ok(changed)
    }

    fn take(&mut self, bar: &Bar, done: Done) -> io::Result<bool> {
        match done {
            Done::Looked(phone) => {
                self.looking = false;
                if phone == self.phone {
                    return Ok(false);
                }
                let came = phone.reachable && !self.phone.reachable;
                self.phone = phone;
                if self.phone.reachable != self.offered {
                    self.hello(bar)?;
                }
                if came {
                    self.searching = None;
                    if !self.open.is_empty() {
                        self.load_threads();
                    }
                }
            }
            Done::Threads(all) => {
                self.loading = false;
                // (nothing's kept once the card is closed)
                if !self.open.is_empty() {
                    match all {
                        Ok(all) => (self.threads, self.error) = (all, None),
                        Err(e) => self.error = Some(e),
                    }
                }
            }
            Done::Thread(id, all) => {
                let Some(thread) = self.thread.as_mut().filter(|thread| thread.id == id) else {
                    return Ok(false);
                };
                thread.loading = false;
                match all {
                    Ok(all) => thread.all = all,
                    Err(e) => eprintln!("a conversation: {e}"),
                }
            }
            Done::Sent(_, _, Ok(())) => {
                self.load_thread();
                self.load_threads();
            }
            Done::Sent(to, draft, Err(e)) => self.not_sent(to, draft, &e),
            Done::Files(files) if files.is_empty() => return Ok(false),
            Done::Files(files) => self.ask(connect::files(&files)),
            Done::Given(request, parcel, done) => {
                let (info, why) = match done {
                    Ok(()) => (Some(self.words.t("sent_to_the_phone", &[])), String::new()),
                    Err(why) => (None, why),
                };
                // (an alarm's ping says itself)
                if let Some(title) = info.as_ref().filter(|_| parcel.kind != "notification") {
                    let text = if parcel.label.is_empty() { &parcel.data } else { &parcel.label };
                    notice::tell("phone", false, title, text);
                }
                bar.send(&FromPill::Receipt { request, info, why })?;
                return Ok(false);
            }
        }
        Ok(true)
    }

    fn load_threads(&mut self) {
        if self.loading || !self.phone.reachable || self.open.is_empty() {
            return;
        }
        self.loading = true;
        let phone = self.phone.id.clone();
        self.work.start(move || Done::Threads(sms::threads(&phone)));
    }

    fn load_thread(&mut self) {
        let Some(thread) = &mut self.thread else { return };
        thread.loading = true;
        let (phone, id) = (self.phone.id.clone(), thread.id);
        self.work.start(move || Done::Thread(id, sms::conversation(&phone, id)));
    }

    /// Whom what's written is for; none: somebody new.
    fn whom(&self) -> Option<i64> {
        self.thread.as_ref().map(|thread| thread.id)
    }

    /// Its fields, with what was begun for them.
    fn write_for(&mut self, whom: Option<i64>) {
        let round = self.draft.round + 1;
        let before = self.drafts.remove(&whom).unwrap_or_default();
        self.draft = Draft { opened: (before.number.clone(), before.text.clone()), round, ..before };
    }

    /// Back to the list; what's begun waits.
    fn leave(&mut self) {
        if self.thread.is_some() || self.new {
            if !self.draft.text.is_empty() {
                self.drafts.insert(self.whom(), self.draft.clone());
            }
            (self.from, self.thread, self.new) = (self.whom(), None, false);
        }
    }

    fn send(&mut self) {
        let to = match &self.thread {
            Some(thread) => To::Thread(thread.id),
            None => To::Number(self.draft.number.clone()),
        };
        let whom = self.whom();
        if self.draft.text.trim().is_empty() || whom.is_none() && self.draft.number.trim().is_empty() {
            return;
        }
        let draft = self.draft.clone();
        // (its fields are empty for the next one)
        self.write_for(whom);
        self.new = false;
        let phone = self.phone.id.clone();
        self.work.start(move || {
            let done = sms::send(&phone, &to, &draft.text);
            Done::Sent(to, draft, done)
        });
    }

    /// What was written is back in its field, unless something else has been begun there.
    fn not_sent(&mut self, to: To, draft: Draft, error: &str) {
        let (whom, who) = match to {
            To::Thread(id) => {
                let named = self.threads.iter().find(|one| one.thread == id);
                (Some(id), named.map(|one| one.names.join(", ")).unwrap_or_default())
            }
            To::Number(number) => (None, number),
        };
        let title = self.words.t("the_message_wasn_t_sent", &[]);
        let about = [("who", who.as_str().into()), ("error", error.into())];
        notice::tell("phone", false, &title, &self.words.t("not_sent_kept", &about));
        let is_open = whom.is_some() && self.whom() == whom || whom.is_none() && self.new;
        if !is_open {
            self.drafts.entry(whom).or_insert(draft);
        } else if self.draft.text.is_empty() {
            self.drafts.insert(whom, draft);
            self.write_for(whom);
        }
    }

    fn show(&self, bar: &Bar) -> io::Result<()> {
        for (instance, settings) in &self.instances {
            let clock = Clock::new(&self.surroundings, settings);
            let at = match &self.thread {
                Some(thread) => At::Thread {
                    names: &thread.names,
                    all: &thread.all,
                    loading: thread.loading,
                    draft: &self.draft,
                },
                None if self.new => At::New { draft: &self.draft },
                None => At::Threads {
                    all: &self.threads,
                    loading: self.loading,
                    error: self.error.as_deref(),
                    from: self.from,
                },
            };
            let (phone, searching) = (&self.phone, self.searching.is_some());
            let shown = Shown { words: &self.words, clock: &clock, phone, searching, at };
            for (part, view) in [(Part::Tab, shown.tab()), (Part::Peek, shown.card())] {
                bar.send(&FromPill::Show { place: Place::of(instance.clone()), part, view })?;
            }
        }
        Ok(())
    }
}
