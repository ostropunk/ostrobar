//! Shows the phone, through KDE Connect. The tab has its battery. The card has what can be done with the
//! phone, and its SMS.

mod connect;
mod setup;
mod share;
mod sms;
mod view;

use connect::{Ask, Phone, ask, look};
use ostrobar_pill::setup::set_up;
use ostrobar_pill::{
    Bar, Clock, Program, RuntimeFolder, SentViews, Settings, Start, Words, Work, first_settings, launch,
    load_texts, notice, now, run, text_setting,
};
use ostrobar_protocol::{
    message::{FromPill, Parcel, ParcelState, Place, Surroundings, ToPill, Value},
    view::Part,
};
use sms::{Message, To};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    io,
    path::PathBuf,
    process::ExitCode,
};
use view::{At, Draft, Shown};

/// How often the phone's state is read while the pill can be seen, in milliseconds.
const SEEN: i64 = 20_000;
/// The same while the pill can't be seen, in milliseconds. It must still be read, so that other pills know
/// whether they can send something to the phone.
const UNSEEN: i64 = 300_000;
/// How long the phone gets to answer a search, in milliseconds.
const ANSWERS: i64 = 4_000;

/// The result of work that was done on another thread.
enum Done {
    Looked(Phone),
    Threads(Result<Vec<Message>, String>),
    Thread(i64, Result<Vec<Message>, String>),
    /// Whether an SMS was sent. The draft is kept here, so that it can be restored if sending failed.
    Sent(To, Draft, Result<(), String>),
    Files(Vec<PathBuf>),
    /// The phone was asked to do something. The text is the key of what to say if that went well.
    Asked(&'static str, Result<(), String>),
    /// KDE Connect was asked to send the files with these names.
    FilesSent(String, Result<(), String>),
    /// Something from another pill was sent on to the phone. The number is the request to answer.
    Given(u64, Parcel, Result<(), String>),
}

/// The conversation that is open.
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
    shelf: RuntimeFolder,
    phone: Phone,
    looking: bool,
    /// The bar has been told that other pills can send things to the phone.
    offered: bool,
    seen: bool,
    open: HashSet<Place>,
    /// When the phone's state is read next.
    next: i64,
    /// Until when the phone is searched for. None if it isn't.
    searching: Option<i64>,
    threads: Vec<Message>,
    loading: bool,
    error: Option<String>,
    thread: Option<Thread>,
    /// The conversation that the user was in before going back to the list.
    from: Option<i64>,
    /// The user is writing to a new number.
    new: bool,
    draft: Draft,
    /// Unfinished messages that aren't on the card now, by conversation. None is the message to a new number.
    drafts: HashMap<Option<i64>, Draft>,
    /// What a screen reader will be told once the card has been shown, because the card itself doesn't say it.
    news: Vec<String>,
    sent: SentViews,
}

fn main() -> ExitCode {
    set_up(&setup::SET_UP).unwrap_or_else(run::<Pill>)
}

impl Program for Pill {
    fn start(bar: &Bar, Start { instances, surroundings, waker, .. }: Start) -> io::Result<Self> {
        let mut pill = Self {
            words: load_texts(&surroundings),
            surroundings,
            instances,
            work: Work::new(waker),
            shelf: RuntimeFolder::new("phone"),
            phone: Phone::default(),
            looking: false,
            offered: false,
            seen: false,
            open: HashSet::new(),
            next: 0,
            searching: None,
            threads: Vec::new(),
            loading: false,
            error: None,
            thread: None,
            from: None,
            new: false,
            draft: Draft::default(),
            drafts: HashMap::new(),
            news: Vec::new(),
            sent: SentViews::default(),
        };
        pill.hello(bar)?;
        pill.look();
        Ok(pill)
    }

    fn handle_message(&mut self, bar: &Bar, message: ToPill) -> io::Result<()> {
        match message {
            ToPill::Settings { instances } => {
                self.sent.retain_entries(&instances);
                self.instances = instances;
                self.look();
            }
            ToPill::Surroundings { surroundings } => {
                self.words = load_texts(&surroundings);
                self.surroundings = surroundings;
                self.hello(bar)?;
            }
            ToPill::Seen { seen } => {
                self.seen = seen;
                if seen {
                    self.look();
                }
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
            ToPill::Action { place, action, value } => self.act(bar, &place, &action, value)?,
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
            }
            // What was sent belongs to the phone now, so the pill can't tell what became of it.
            ToPill::ParcelState { request, .. } => {
                bar.send(&FromPill::ParcelState { request, state: ParcelState::Unknown })?;
            }
            _ => {}
        }
        Ok(())
    }

    fn update(&mut self, bar: &Bar) -> io::Result<()> {
        while let Some(done) = self.work.take_result() {
            self.take(bar, done)?;
        }
        let now = now();
        if self.searching.is_some_and(|until| until <= now) {
            self.searching = None;
            self.look();
        }
        if self.next <= now {
            self.look();
        }
        self.show(bar)?;
        self.tell(bar)
    }

    fn next_wake(&self) -> Option<i64> {
        Some(self.searching.unwrap_or(i64::MAX).min(self.next))
    }
}

impl Pill {
    fn act(&mut self, bar: &Bar, place: &Place, action: &str, value: Option<Value>) -> io::Result<()> {
        let typed = if let Some(Value::Text(text)) = value { text } else { String::new() };
        match action {
            "ring" => self.ask(Ask::Ring),
            "clipboard" => self.ask(Ask::Clipboard),
            "search" => self.search(),
            "app" => {
                launch(&["kdeconnect-app"]);
                bar.close_for_window(place)?;
            }
            "files" => {
                let title = self.words.t("send_to_the_phone", &[]);
                self.work.start(move || Done::Files(ostrobar_bus::files::choose(&title)));
                bar.close_for_window(place)?;
            }
            "new" => {
                self.leave();
                self.new = true;
                self.write_for(None);
                return self.write_at(bar, place);
            }
            "back" => self.leave(),
            // The bar itself shows what is typed, so it is only stored here.
            "text" => self.draft.text = typed,
            "number" => self.draft.number = typed,
            "send" => {
                self.send();
                if self.thread.is_some() {
                    return self.write_at(bar, place);
                }
            }
            _ => {
                let id = action.strip_prefix("thread:").and_then(|id| id.parse::<i64>().ok());
                let Some(one) = id.and_then(|id| self.threads.iter().find(|one| one.thread == id)) else {
                    return Ok(());
                };
                let (id, names) = (one.thread, one.names.join(", "));
                self.thread = Some(Thread { id, names, all: Vec::new(), loading: false });
                self.write_for(Some(id));
                self.load_thread();
                return self.write_at(bar, place);
            }
        }
        Ok(())
    }

    /// Shows the card with the keyboard focus in the field where the user writes.
    fn write_at(&mut self, bar: &Bar, place: &Place) -> io::Result<()> {
        self.show(bar)?;
        bar.open(place.clone(), Part::Full)
    }

    /// Tells the bar about the commands, and about what other pills can send. They can only send something
    /// while the phone can be reached.
    fn hello(&mut self, bar: &Bar) -> io::Result<()> {
        self.offered = self.phone.reachable;
        let receivers = self.offered.then(|| share::receiver(self.words.t("phone", &[])));
        bar.hello(&["ring", "status"], receivers.into_iter().collect())
    }

    /// The answer to the command `ostrobar phone status`.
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
        // There is only one phone, so the first entry decides which it is.
        let wanted = text_setting(first_settings(&self.instances), "device").to_owned();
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
        let went_well = if what == Ask::Ring { "the_phone_is_ringing" } else { "sent_to_the_phone" };
        self.work.start(move || Done::Asked(went_well, ask(&phone, &what)));
    }

    fn send_files(&mut self, files: &[PathBuf]) {
        let phone = self.phone.id.clone();
        let names = files.iter().filter_map(|file| file.file_name());
        let names = names.map(|name| name.to_string_lossy()).collect::<Vec<_>>().join(", ");
        let files = connect::files(files);
        self.work.start(move || Done::FilesSent(names, ask(&phone, &files)));
    }

    /// Tells a screen reader the news, where the card is open.
    fn tell(&mut self, bar: &Bar) -> io::Result<()> {
        for text in std::mem::take(&mut self.news) {
            for place in &self.open {
                bar.send(&FromPill::Announce { place: place.clone(), text: text.clone() })?;
            }
        }
        Ok(())
    }

    fn take(&mut self, bar: &Bar, done: Done) -> io::Result<()> {
        match done {
            Done::Looked(phone) => {
                self.looking = false;
                let came = phone.reachable && !self.phone.reachable;
                self.phone = phone;
                if self.phone.reachable != self.offered {
                    self.hello(bar)?;
                }
                if came {
                    self.searching = None;
                    self.news.push(format!("{}, {}", self.phone.name, self.words.t("reachable", &[])));
                    if !self.open.is_empty() {
                        self.load_threads();
                    }
                }
            }
            Done::Threads(all) => {
                self.loading = false;
                // No messages are kept after the card is closed.
                if !self.open.is_empty() {
                    match all {
                        Ok(all) => (self.threads, self.error) = (all, None),
                        Err(e) => self.error = Some(e),
                    }
                }
            }
            Done::Thread(id, all) => {
                let Some(thread) = self.thread.as_mut().filter(|thread| thread.id == id) else {
                    return Ok(());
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
            Done::Asked(went_well, done) => {
                let done = done.inspect_err(|e| eprintln!("the phone: {e}"));
                self.news.push(self.words.t(if done.is_ok() { went_well } else { "that_didn_t_work" }, &[]));
            }
            Done::Files(files) if files.is_empty() => {}
            Done::Files(files) => self.send_files(&files),
            // The card closed when the files were chosen, so a notification says how it went. KDE Connect sends
            // the files by itself after this, and doesn't say when they have arrived.
            Done::FilesSent(names, Ok(())) => {
                notice::show("phone", false, &self.words.t("sending_to_the_phone", &[]), &names);
            }
            Done::FilesSent(_, Err(e)) => {
                eprintln!("the phone: {e}");
                let title = self.words.t("the_files_weren_t_sent", &[]);
                notice::show("phone", false, &title, &self.words.t("that_didn_t_work", &[]));
            }
            Done::Given(request, parcel, done) => {
                let (info, why) = match done {
                    Ok(()) => (Some(self.words.t("sent_to_the_phone", &[])), String::new()),
                    Err(why) => (None, why),
                };
                // A notification, such as an alarm, is seen on the phone itself, so it isn't confirmed here.
                if let Some(title) = info.as_ref().filter(|_| parcel.kind != "notification") {
                    let text = if parcel.label.is_empty() { &parcel.data } else { &parcel.label };
                    notice::show("phone", false, title, text);
                }
                bar.send(&FromPill::Receipt { request, info, why })?;
            }
        }
        Ok(())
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

    /// Returns the conversation that the user is writing in. Returns None if the message is to a new number.
    fn whom(&self) -> Option<i64> {
        self.thread.as_ref().map(|thread| thread.id)
    }

    /// Prepares new fields for a conversation or a new number, with the message that was begun there earlier.
    fn write_for(&mut self, whom: Option<i64>) {
        let round = self.draft.round + 1;
        let before = self.drafts.remove(&whom).unwrap_or_default();
        self.draft = Draft { opened: (before.number.clone(), before.text.clone()), round, ..before };
    }

    /// Goes back to the list. A message that was begun is kept for later.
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
        // The fields are emptied for the next message.
        self.write_for(whom);
        self.new = false;
        let phone = self.phone.id.clone();
        self.work.start(move || {
            let done = sms::send(&phone, &to, &draft.text);
            Done::Sent(to, draft, done)
        });
    }

    /// Tells the user that the message wasn't sent, and puts it back in its field. If the user has begun
    /// another message there, that one stays.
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
        notice::show("phone", false, &title, &self.words.t("not_sent_kept", &about));
        let is_open = whom.is_some() && self.whom() == whom || whom.is_none() && self.new;
        if !is_open {
            self.drafts.entry(whom).or_insert(draft);
        } else if self.draft.text.is_empty() {
            self.drafts.insert(whom, draft);
            self.write_for(whom);
        }
    }

    fn show(&mut self, bar: &Bar) -> io::Result<()> {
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
            let views = [(Part::Tab, shown.tab()), (Part::Peek, shown.card())];
            self.sent.show(bar, &Place::of(instance.clone()), views)?;
        }
        Ok(())
    }
}
