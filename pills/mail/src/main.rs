//! The mail pill: the number of unread mails on the bar, and a whole mail program for one account.

mod account;
mod contacts;
mod html;
mod imap;
mod letters;
mod model;
mod office;
mod outside;
mod view;
mod wire;

use account::{Account, Locked};
use contacts::Contacts;
use letters::{Draft, Kind, Unsent};
use model::{Envelope, Letter, Original, Picture};
use office::{Done, Filter, INBOX, Job, Known, Mark, Office, PAGE, Role, To, Wanted, locked};
use ostrobar_bus::{
    files,
    notices::{self, Notice, Used},
};
use ostrobar_pill::{
    Bar, Clock, NextEvent, RuntimeFolder, Settings, Waker, Words, Work, file, load_texts, notice, now,
    text_setting, web,
};
use ostrobar_protocol::{
    message::{FromPill, ParcelState, Place, Receiver, Surroundings, ToPill, Value},
    view::{Part, View},
};
use serde_json::Value as Json;
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    io,
    path::PathBuf,
    sync::{Arc, Mutex},
};
use view::{Client, DISCARD, Door, SAVE, Shown, Writing};

const COMMANDS: [&str; 4] = ["toggle", "compose", "fullscreen", "unlock"];
const NOTICES: &str = "mail.notices";
const COMPOSE: &str = "mail.compose";
/// The question that other pills ask about a notification.
const NOTICE: &str = "notice";
/// The name that our own notifications have as their desktop entry.
const ENTRY: &str = "ostrobar-mail";
/// The most unread mails that are shown in the peek, with the newest first.
const PEEKED: usize = 8;
/// How often the pill checks whether the keyring has been unlocked, in milliseconds. The user isn't asked
/// anything.
const LOOKS: i64 = 20_000;
/// Only this many of a mail's first pictures are checked for ones to fetch from the web.
const PICTURES: usize = 40;

/// A result from something other than the mail server.
enum Came {
    Files(Vec<PathBuf>),
    /// A picture from the web. It has the number of the request for the mail it belongs to, its place among
    /// the mail's pictures, and its file, or `None` if it couldn't be fetched.
    Picture(u64, usize, Option<PathBuf>),
    /// The user did something with one of our notifications. The number is the mail's.
    Used(u32, Used),
}

/// The setting for what to do with a mail that the user leaves before it is saved.
const UNSAVED: &str = "unsaved";

/// Why the original of a mail was asked for.
enum For {
    Answer(Kind),
    /// To send a reply that the user has written in a notification.
    Reply(String),
}

struct Pill {
    surroundings: Surroundings,
    words: Words,
    clock: Clock,
    instances: BTreeMap<String, Settings>,
    folder: PathBuf,
    waker: Waker,
    work: Work<Came>,
    shelf: RuntimeFolder,
    /// The attachments of the drafts that the user goes on writing.
    files: RuntimeFolder,
    account: Option<Account>,
    office: Option<Office>,
    known: Known,
    /// The senders whose pictures from the web are shown without asking.
    trusted: BTreeSet<String>,
    door: Door,
    looks: i64,
    unread: usize,
    newest: Vec<Envelope>,
    client: Client,
    open: HashMap<Place, Part>,
    rows: u16,
    /// The number of the last request. `list` and `letter` are the numbers of the last request for a list and
    /// for a mail, so that answers to older ones can be ignored.
    asked: u64,
    list: u64,
    letter: u64,
    /// The list may not be the same as on the server any more.
    stale: bool,
    wants: HashMap<u64, For>,
    /// The mail that the user has left, until its draft is saved.
    left: Option<Writing>,
    /// The replies from notifications that are being sent. The key is the request, and the value is the
    /// number of the mail that is answered.
    quick: HashMap<u64, u32>,
    sent: HashMap<(String, Part), View>,
}

fn main() -> io::Result<()> {
    if files::chooses_apart() {
        return Ok(());
    }
    // This must be done before the pill has a password in its memory.
    ostrobar_pill::protect_memory();
    let mut bar = Bar::connect();
    let surroundings = Surroundings::default();
    let waker = bar.waker()?;
    let mut pill = Pill {
        words: load_texts(&surroundings),
        clock: Clock::new(&surroundings, &Settings::default()),
        surroundings,
        instances: BTreeMap::new(),
        folder: PathBuf::new(),
        work: Work::new(waker.clone()),
        waker,
        shelf: RuntimeFolder::new("mail"),
        files: RuntimeFolder::new("mail-drafts"),
        account: None,
        office: None,
        known: Arc::new(Mutex::new(Contacts::default())),
        trusted: BTreeSet::new(),
        door: Door::NoAccount,
        looks: 0,
        unread: 0,
        newest: Vec::new(),
        client: Client { wanted: inbox(), ..Client::default() },
        open: HashMap::new(),
        rows: 0,
        asked: 0,
        list: 0,
        letter: 0,
        stale: true,
        wants: HashMap::new(),
        left: None,
        quick: HashMap::new(),
        sent: HashMap::new(),
    };
    loop {
        match bar.next_until(pill.next())? {
            NextEvent::End => return Ok(()),
            NextEvent::Wake => pill.look_around(&bar)?,
            NextEvent::Message(message) => pill.hear(&bar, *message)?,
        }
        pill.show(&bar)?;
    }
}

fn inbox() -> Wanted {
    Wanted { folder: INBOX.into(), ..Wanted::default() }
}

impl Pill {
    fn t(&self, key: &str) -> String {
        self.words.t(key, &[])
    }

    fn ask(&self, job: Job) {
        if let Some(office) = &self.office {
            office.ask(job);
        }
    }

    fn number(&mut self) -> u64 {
        self.asked += 1;
        self.asked
    }

    /// Whether the pill is on a bar, and doesn't only run as a service.
    fn has_card(&self) -> bool {
        !self.surroundings.service && !self.instances.is_empty()
    }

    fn next(&self) -> Option<i64> {
        matches!(self.door, Door::Locked).then_some(self.looks)
    }

    fn greet(&mut self, bar: &Bar, surroundings: Surroundings) -> io::Result<()> {
        self.words = load_texts(&surroundings);
        self.clock = Clock::new(&surroundings, &Settings::default());
        self.surroundings = surroundings;
        let receiver = |id: &str, types: &[&str], questions: &[&str]| Receiver {
            id: id.into(),
            types: types.iter().map(ToString::to_string).collect(),
            questions: questions.iter().map(ToString::to_string).collect(),
            label: self.words.t("mail", &[]),
            icon: "mail".into(),
            shows: false,
        };
        let receivers = vec![receiver(NOTICES, &[], &[NOTICE]), receiver(COMPOSE, &outside::TAKES, &[])];
        bar.hello(&COMMANDS, receivers)
    }

    /// Reads the account if that hasn't been done, since the user may have added one by now.
    fn look_for_account(&mut self) {
        if self.office.is_some() {
            return;
        }
        let Some(account) = account::read() else { return };
        *locked(&self.known) = Contacts::read(&self.folder, &account.address());
        let (shelf, files) = (self.shelf.clone(), self.files.clone());
        let (known, waker) = (self.known.clone(), self.waker.clone());
        self.office = Some(Office::start(account.clone(), known, shelf, files, waker));
        self.account = Some(account);
        self.door = Door::Locked;
        self.unlock(false);
    }

    fn unlock(&mut self, prompt: bool) {
        self.looks = now() + LOOKS;
        self.ask(Job::Unlock { prompt });
    }

    fn hear(&mut self, bar: &Bar, message: ToPill) -> io::Result<()> {
        match message {
            ToPill::Hello { instances, surroundings, state_dir, .. } => {
                self.instances = instances;
                self.folder = PathBuf::from(state_dir);
                self.trusted = file::read(&self.folder.join("pictures.json"));
                self.greet(bar, surroundings)?;
                self.look_for_account();
            }
            ToPill::Settings { instances } => {
                self.sent.retain(|(name, _), _| instances.contains_key(name));
                self.instances = instances;
            }
            ToPill::Surroundings { surroundings } if surroundings != self.surroundings => {
                self.greet(bar, surroundings)?;
            }
            ToPill::Opened { place, part, rows } => {
                self.rows = rows;
                self.look_for_account();
                let before = self.open.insert(place, part);
                if part == Part::Full {
                    self.enter();
                    // The mail came before the card had opened. The card is opened again to move the keyboard
                    // focus to the mail.
                    let is_new = before != Some(Part::Full);
                    if is_new && self.client.letter.is_some() && self.is_about_the_letter() {
                        self.open_card(bar)?;
                    }
                }
            }
            ToPill::Closed { place, .. } => {
                self.open.remove(&place);
                if !self.is_open() {
                    self.client.said.clear();
                    self.client.focus = None;
                    self.put_away();
                    if self.client.writing.as_ref().is_some_and(|one| one.draft.is_empty()) {
                        self.client.writing = None;
                    }
                }
            }
            ToPill::Action { place, action, value } => self.act(bar, &place, &action, value)?,
            ToPill::Key { place, action, at } => {
                let action = action.strip_prefix("mail.").unwrap_or(&action).to_owned();
                self.press(bar, &place, &action, at.as_deref())?;
            }
            ToPill::Call { request, command, .. } => {
                self.called(bar, &command)?;
                bar.reply(request, true, "")?;
            }
            ToPill::Question { request, question, data, .. } => {
                // Only while the pill is on the bar, because its tab then shows the new mail.
                let ours = question == NOTICE && self.has_card() && data["entry"] == ENTRY;
                let answer = if ours { true.into() } else { Json::Null };
                bar.send(&FromPill::Answer { request, answer })?;
            }
            ToPill::Parcel { request, parcel, .. } => {
                let draft = outside::draft(&parcel, &self.clock);
                let info = draft.is_some().then(String::new);
                bar.send(&FromPill::Receipt { request, info, why: String::new() })?;
                if let Some(draft) = draft {
                    self.compose(bar, draft)?;
                }
            }
            ToPill::ParcelState { request, .. } => {
                bar.send(&FromPill::ParcelState { request, state: ParcelState::Unknown })?;
            }
            ToPill::Forget => {
                locked(&self.known).forget();
                self.trusted.clear();
                file::save(&self.folder.join("pictures.json"), &self.trusted);
            }
            _ => {}
        }
        Ok(())
    }

    fn is_open(&self) -> bool {
        self.open.values().any(|part| *part == Part::Full)
    }

    /// Whether the keyboard focus should be on the open mail.
    fn is_about_the_letter(&self) -> bool {
        self.client.writing.is_none() && self.client.focus.as_deref() == Some("head")
    }

    /// Called when the full card opens. Reads the list and the folders again if something is new.
    fn enter(&mut self) {
        if self.door == Door::Open && (self.stale || self.client.news > 0) {
            self.read_list();
            self.ask(Job::Folders);
        }
    }

    /// Opens the full card, with the keyboard focus where the view says.
    fn open_card(&mut self, bar: &Bar) -> io::Result<()> {
        self.show(bar)?;
        let place = self.open.iter().find(|(_, part)| **part == Part::Full).map(|(place, _)| place.clone());
        let first = || self.instances.keys().next().cloned().map(Place::of);
        match place.or_else(first) {
            Some(place) => bar.open(place, Part::Full),
            None => Ok(()),
        }
    }

    fn client_program(&self) -> String {
        let client = self.instances.values().find_map(|one| one.get("client")?.as_str().map(str::trim));
        client.filter(|client| !client.is_empty()).unwrap_or("aerc").into()
    }

    fn called(&mut self, bar: &Bar, command: &str) -> io::Result<()> {
        match command {
            "unlock" => self.unlock(true),
            "compose" => self.compose(bar, Draft::default())?,
            _ if !self.has_card() => outside::open(&self.client_program(), ""),
            "fullscreen" => {
                self.client.whole = !self.is_open() || !self.client.whole;
                self.open_card(bar)?;
            }
            _ => match self.open.keys().next() {
                Some(place) => bar.close(place)?,
                None => self.open_card(bar)?,
            },
        }
        Ok(())
    }

    fn compose(&mut self, bar: &Bar, draft: Draft) -> io::Result<()> {
        if !self.has_card() {
            outside::open(&self.client_program(), &outside::mailto(&draft));
            return Ok(());
        }
        self.write(draft);
        self.open_card(bar)
    }

    /// Starts writing a draft. If the new draft is empty and the user has already started another, that one
    /// is shown again instead, so that nothing is lost.
    fn write(&mut self, draft: Draft) {
        if !draft.is_empty() {
            self.keep_draft();
        }
        let before = self.client.writing.take();
        let goes_on = before.filter(|one| draft.is_empty() && !one.draft.is_empty());
        let mut writing = goes_on.unwrap_or_else(|| Writing {
            with_cc: !draft.cc.is_empty(),
            saved: draft.clone(),
            draft,
            ..Writing::default()
        });
        (writing.leaves, writing.is_back) = (None, false);
        self.client.round += 1;
        let round = self.client.round;
        let first = if writing.draft.to.is_empty() { "to" } else { "body" };
        self.client.focus = Some(format!("{first}:{round}"));
        self.client.said.clear();
        self.client.writing = Some(Writing { opened: writing.draft.clone(), round, ..writing });
    }

    /// Called when the card has closed. Saves the draft, and has the fields show all of it when the card opens
    /// again, since they are then new.
    fn put_away(&mut self) {
        self.keep_draft();
        if let Some(writing) = &mut self.client.writing {
            writing.leaves = None;
            writing.is_back = !writing.sending && !writing.kept.is_empty();
            if writing.is_back {
                self.client.focus = Some("goOn".into());
            }
            writing.opened.clone_from(&writing.draft);
        }
    }

    /// Saves the draft on the server, if the user has written something in it since the last time.
    fn keep_draft(&mut self) {
        let (Some(account), Some(writing)) = (&self.account, &mut self.client.writing) else { return };
        if writing.sending || writing.draft.is_empty() || writing.draft == writing.saved {
            return;
        }
        let (id, old) = (letters::draft_id(account), writing.kept.clone());
        writing.kept.push(id.clone());
        writing.saved.clone_from(&writing.draft);
        let draft = Box::new(writing.draft.clone());
        self.ask(Job::Keep { draft, id, old });
    }

    fn read_list(&mut self) {
        // Reads as many as there were, so that the list doesn't get shorter while the user reads it.
        let count = self.client.page.mails.len().max(PAGE);
        self.ask_for_list(0, count);
    }

    fn ask_for_list(&mut self, from: usize, count: usize) {
        self.list = self.number();
        self.client.loading = true;
        (self.stale, self.client.news) = (false, if from == 0 { 0 } else { self.client.news });
        self.ask(Job::List { ask: self.list, wanted: self.client.wanted.clone(), from, count });
    }

    /// Shows another folder, filter or search.
    fn want(&mut self, wanted: Wanted) {
        self.client.wanted = wanted;
        self.client.page = office::Page::default();
        self.client.at = 0;
        self.client.focus = Some("list".into());
        self.ask_for_list(0, PAGE);
    }

    fn open_mail(&mut self, folder: &str, uid: u32) {
        self.letter = self.number();
        (self.client.opening, self.client.at) = (true, uid);
        self.client.writing = self.client.writing.take().filter(|one| !one.draft.is_empty());
        self.ask(Job::Open { ask: self.letter, folder: folder.into(), uid });
    }

    /// Returns the mail that a shortcut is about. If the keyboard focus is on the list, it is the chosen mail
    /// there, and otherwise the open one. If that one doesn't exist, it is the other.
    fn meant(&self, at: Option<&str>) -> Option<(String, u32)> {
        let folder = &self.client.page.folder;
        let listed = self.client.page.mails.iter().find(|mail| mail.uid == self.client.at);
        let listed = listed.map(|mail| (folder.clone(), mail.uid));
        let open = self.client.letter.as_ref().map(|one| (one.folder.clone(), one.uid));
        if at == Some("list") { listed.or(open) } else { open.or(listed) }
    }

    fn act(&mut self, bar: &Bar, place: &Place, action: &str, value: Option<Value>) -> io::Result<()> {
        let typed = if let Some(Value::Text(text)) = value { text } else { String::new() };
        let (what, which) = action.split_once(':').unwrap_or((action, ""));
        let number = which.parse::<usize>().ok();
        let wanted = self.client.wanted.clone();
        match what {
            "unlock" => self.unlock(true),
            "new" => {
                if let Some(uid) = number {
                    self.open_mail(INBOX, uid as u32);
                    self.client.focus = Some("head".into());
                    self.open_card(bar)?;
                }
            }
            "folder" => {
                if let Some(folder) = number.and_then(|i| self.client.folders.get(i)) {
                    let folder = folder.name.clone();
                    self.client.round += 1;
                    self.want(Wanted { folder, ..Wanted::default() });
                }
            }
            "filter" => {
                let filter = Filter::ALL.into_iter().find(|(_, key)| *key == which);
                let filter = filter.map_or_else(Filter::default, |(filter, _)| filter);
                self.want(Wanted { filter, ..wanted });
            }
            "search" => {
                self.want(Wanted { query: typed.trim().into(), ..wanted });
                self.open_card(bar)?;
            }
            "at" => {
                self.client.at = typed.parse().unwrap_or(self.client.at);
            }
            "open" => {
                if let Ok(uid) = typed.parse() {
                    let folder = self.client.page.folder.clone();
                    let is_draft =
                        self.client.folders.iter().any(|one| one.name == folder && one.role == Role::Drafts);
                    if is_draft {
                        self.letter = self.number();
                        self.client.at = uid;
                        self.ask(Job::GoOn { ask: self.letter, folder, uid });
                    } else {
                        self.client.focus = Some("head".into());
                        self.open_mail(&folder, uid);
                    }
                }
            }
            "more" => self.ask_for_list(self.client.page.mails.len(), PAGE),
            "link" => {
                if let Some(link) = number.and_then(|i| self.links().nth(i)) {
                    self.follow(bar, &link)?;
                }
            }
            "file" | "save" => self.save(which.parse().ok(), what == "file"),
            "pictures" => self.fetch_pictures(),
            "always" => {
                if let Some(letter) = &self.client.letter {
                    self.trusted.insert(letter.from.addr.to_lowercase());
                    file::save(&self.folder.join("pictures.json"), &self.trusted);
                }
                self.fetch_pictures();
            }
            "to" | "cc" | "subject" | "body" if which.is_empty() => self.typed(what, typed),
            "person" => self.add_person(&typed),
            "withCc" => {
                if let Some(writing) = &mut self.client.writing {
                    writing.with_cc = true;
                    self.client.focus = Some(format!("cc:{}", writing.round));
                    self.open_card(bar)?;
                }
            }
            "drop" => {
                if let (Some(writing), Some(i)) = (&mut self.client.writing, number)
                    && i < writing.draft.files.len()
                {
                    writing.draft.files.remove(i);
                }
            }
            "attach" => {
                let title = self.t("attach_files");
                self.work.start(move || Came::Files(files::choose_apart(&title)));
                bar.close_for_window(place)?;
            }
            "send" => {
                if !typed.is_empty() {
                    self.typed("body", typed);
                }
                self.send(bar)?;
            }
            "cancel" => self.cancel(bar, place)?,
            "leave" | "stay" | "dontAsk" | "goOn" | "keep" | "discard" => {
                self.answer(bar, place, what, which)?
            }
            _ => self.press(bar, place, what, None)?,
        }
        Ok(())
    }

    /// The user wants to leave the mail that they are writing. If something in it isn't saved, the setting says
    /// what to do.
    fn cancel(&mut self, bar: &Bar, place: &Place) -> io::Result<()> {
        let Some(writing) = &mut self.client.writing else { return Ok(()) };
        let is_changed = !writing.sending && !writing.draft.is_empty() && writing.draft != writing.saved;
        let settings = self.instances.get(&place.instance);
        match settings.map(|settings| text_setting(settings, UNSAVED)).unwrap_or_default() {
            _ if !is_changed => self.leave(bar, false),
            SAVE => self.leave(bar, true),
            DISCARD => self.leave(bar, false),
            _ => {
                writing.leaves = Some(false);
                self.client.said.clear();
                self.client.focus = Some("saveDraft".into());
                self.open_card(bar)
            }
        }
    }

    /// The user has answered the question that `cancel` asks, or the one when the card opens again.
    fn answer(&mut self, bar: &Bar, place: &Place, what: &str, which: &str) -> io::Result<()> {
        match what {
            "leave" => {
                let always = self.client.writing.as_ref().is_some_and(|one| one.leaves == Some(true));
                if always {
                    self.remember(bar, place, which)?;
                }
                self.leave(bar, which == SAVE)?;
            }
            "keep" => self.leave(bar, true)?,
            "discard" => {
                let gone = self.client.writing.take().map(|one| one.kept).unwrap_or_default();
                self.ask(Job::Discard(gone));
                self.leave(bar, false)?;
                self.client.said = self.t("deleted");
                self.drafts_changed();
            }
            "stay" | "goOn" => {
                if let Some(writing) = &mut self.client.writing {
                    (writing.leaves, writing.is_back) = (None, false);
                    self.client.focus = Some(format!("body:{}", writing.round));
                    self.open_card(bar)?;
                }
            }
            "dontAsk" => {
                if let Some(always) = self.client.writing.as_mut().and_then(|one| one.leaves.as_mut()) {
                    *always = !*always;
                }
            }
            _ => {}
        }
        Ok(())
    }

    /// Goes back to the mails. A draft that was saved before stays as it is if this one isn't saved.
    fn leave(&mut self, bar: &Bar, saves: bool) -> io::Result<()> {
        if saves {
            // If it was saved when the card closed, nothing more comes from the server to tell about.
            if self.client.writing.as_ref().is_some_and(|one| one.draft == one.saved) {
                self.client.said = self.t("saved_in_drafts");
            }
            self.keep_draft();
        }
        self.left = self.client.writing.take().filter(|_| saves);
        let focus = if self.client.letter.is_some() { "head" } else { "list" };
        self.client.focus = Some(focus.into());
        self.open_card(bar)
    }

    /// Changes the setting for what to do with a mail that isn't saved, so that the user isn't asked again.
    fn remember(&mut self, bar: &Bar, place: &Place, answer: &str) -> io::Result<()> {
        let instance = place.instance.clone();
        // It is changed here right away, as it will be when the bar sends the new settings.
        if let Some(settings) = self.instances.get_mut(&instance) {
            settings.insert(UNSAVED.into(), answer.into());
        }
        bar.send(&FromPill::Set { instance, setting: UNSAVED.into(), value: answer.into() })
    }

    /// Does what a shortcut stands for. Many of the buttons use this too.
    fn press(&mut self, bar: &Bar, place: &Place, action: &str, at: Option<&str>) -> io::Result<()> {
        let meant = self.meant(at);
        match action {
            "reply" | "replyAll" | "forward" => {
                let Some((folder, uid)) = meant else { return Ok(()) };
                let kind = match action {
                    "reply" => Kind::Reply,
                    "replyAll" => Kind::ReplyAll,
                    _ => Kind::Forward,
                };
                let ask = self.number();
                self.wants.insert(ask, For::Answer(kind));
                self.ask(Job::Original { ask, folder, uid });
            }
            // This is Ctrl+Enter in one of the fields above the mail's text. The text itself sends its own action.
            "send" => self.send(bar)?,
            "compose" => {
                self.write(Draft::default());
                self.open_card(bar)?;
            }
            "archive" | "delete" => {
                let to = if action == "archive" { To::Archive } else { To::Trash };
                if let Some((folder, uid)) = meant {
                    self.take_out(&folder, uid);
                    // A screen reader says a message only when it changes, so the one before goes away first.
                    self.client.said.clear();
                    self.ask(Job::Move { folder, uid, to });
                    self.open_card(bar)?;
                }
            }
            "read" | "star" => {
                if let Some((folder, uid)) = meant {
                    self.mark(folder, uid, if action == "read" { Mark::Seen } else { Mark::Starred });
                }
            }
            "unreadOnly" => {
                let other =
                    if self.client.wanted.filter == Filter::Unread { Filter::All } else { Filter::Unread };
                self.want(Wanted { filter: other, ..self.client.wanted.clone() });
            }
            "search" => {
                self.client.focus = Some(format!("search:{}", self.client.round));
                self.open_card(bar)?;
            }
            "refresh" => {
                self.read_list();
                self.ask(Job::Folders);
                self.ask(Job::Unread);
            }
            "fullscreen" | "whole" => self.client.whole = !self.client.whole,
            "next" | "previous" => {
                let mails = &self.client.page.mails;
                let now = mails.iter().position(|mail| mail.uid == self.client.at);
                let next = match now {
                    None => 0,
                    Some(i) if action == "next" => i + 1,
                    Some(i) => i.saturating_sub(1),
                };
                if let Some(mail) = mails.get(next) {
                    let (folder, uid) = (self.client.page.folder.clone(), mail.uid);
                    if self.client.letter.is_some() && at != Some("list") {
                        self.open_mail(&folder, uid);
                    }
                    self.client.at = uid;
                }
            }
            "link" => {
                let paragraph = at.and_then(|at| at.strip_prefix("p:")).unwrap_or("0").to_owned();
                let first = self.first_link(&paragraph);
                if let Some(link) = first {
                    self.follow(bar, &link)?;
                }
            }
            _ => eprintln!("{}: nothing does \"{action}\"", place.instance),
        }
        Ok(())
    }

    /// Returns where the links in the open mail go, in order.
    fn links(&self) -> impl Iterator<Item = String> {
        let letter = self.client.letter.as_ref();
        let pieces = letter.map(|one| html::pieces(&one.body, &one.links)).unwrap_or_default();
        pieces.into_iter().filter_map(|piece| match piece {
            html::Piece::Link(_, to) => Some(to),
            _ => None,
        })
    }

    /// Returns the first link in one of the mail's paragraphs. `paragraph` is its number in the view.
    fn first_link(&self, paragraph: &str) -> Option<String> {
        let letter = self.client.letter.as_ref()?;
        let all = view::paragraphs(&letter.body);
        let text = all.get(paragraph.parse::<usize>().ok()?)?;
        html::pieces(text, &letter.links).into_iter().find_map(|piece| match piece {
            html::Piece::Link(_, to) => Some(to),
            _ => None,
        })
    }

    fn follow(&mut self, bar: &Bar, link: &str) -> io::Result<()> {
        match link.strip_prefix("mailto:") {
            Some(to) => {
                let to = to.split('?').next().unwrap_or_default().into();
                self.compose(bar, Draft { to, ..Draft::default() })
            }
            None => {
                web::open_in_browser(link);
                self.close(bar)
            }
        }
    }

    fn close(&self, bar: &Bar) -> io::Result<()> {
        self.open.keys().try_for_each(|place| bar.close_for_window(place))
    }

    fn save(&mut self, part: Option<u32>, open: bool) {
        let letter = self.client.letter.as_ref();
        let file = letter.and_then(|one| one.attachments.iter().find(|file| Some(file.part) == part));
        if let (Some(letter), Some(file)) = (letter, file) {
            let (folder, uid, name) = (letter.folder.clone(), letter.uid, file.name.clone());
            self.client.said.clear();
            self.ask(Job::Save { folder, uid, part: file.part, name, open });
        }
    }

    /// Fetches the open mail's pictures from the web. The senders can then see that the mail has been read,
    /// so this is only done when the user wants it.
    fn fetch_pictures(&mut self) {
        let Some(letter) = &self.client.letter else { return };
        for (i, picture) in letter.pictures.iter().enumerate().take(PICTURES) {
            let Picture::Away(address, _) = picture else { continue };
            let (ask, shelf, address) = (self.letter, self.shelf.clone(), address.clone());
            self.work.start(move || {
                let got = shelf.save(&format!("web-{ask}-{i}"), |path| {
                    let agent = web::user_agent("mail");
                    web::download(&address, &agent, path).map_err(|e| io::Error::other(format!("{e:?}")))
                });
                Came::Picture(ask, i, got.map_err(|e| eprintln!("a picture from the web: {e}")).ok())
            });
        }
    }

    fn typed(&mut self, field: &str, text: String) {
        let Some(writing) = &mut self.client.writing else { return };
        self.client.said.clear();
        let draft = &mut writing.draft;
        match field {
            "subject" => draft.subject = text,
            "body" => draft.body = text,
            _ => {
                // The user is typing what comes after the last comma.
                let last = text.rsplit(',').next().unwrap_or_default().to_owned();
                writing.people = locked(&self.known).like(&last);
                writing.in_cc = field == "cc";
                if writing.in_cc { draft.cc = text } else { draft.to = text }
            }
        }
        if matches!(field, "subject" | "body") {
            writing.people.clear();
        }
        // The last of what was typed may come after the card has closed.
        if !self.is_open() {
            self.put_away();
        }
    }

    /// Replaces what the user has typed of a name with the suggestion.
    fn add_person(&mut self, which: &str) {
        let Some(writing) = &mut self.client.writing else { return };
        let Some(one) = which.parse::<usize>().ok().and_then(|i| writing.people.get(i)) else { return };
        let whole = one.whole();
        let add = |text: &str| {
            let before = text.rsplit_once(',').map_or(String::new(), |(before, _)| format!("{before}, "));
            format!("{before}{whole}, ")
        };
        if writing.in_cc {
            writing.draft.cc = add(&writing.draft.cc);
            writing.opened.cc.clone_from(&writing.draft.cc);
        } else {
            writing.draft.to = add(&writing.draft.to);
            writing.opened.to.clone_from(&writing.draft.to);
        }
        writing.people.clear();
    }

    /// Sends the draft. If it has no subject, the user is first asked for one.
    fn send(&mut self, bar: &Bar) -> io::Result<()> {
        let ask = self.number();
        let Some(writing) = &mut self.client.writing else { return Ok(()) };
        if writing.sending {
            return Ok(());
        }
        if writing.draft.recipients().is_empty() {
            self.client.said = self.t("add_a_recipient");
            return Ok(());
        }
        if writing.draft.subject.trim().is_empty() && !writing.asked {
            writing.asked = true;
            self.client.focus = Some(format!("subject:{}", writing.round));
            self.client.said = self.t("ask_for_subject");
            return self.open_card(bar);
        }
        writing.sending = true;
        let (draft, kept) = (Box::new(writing.draft.clone()), writing.kept.clone());
        self.client.said.clear();
        self.ask(Job::Send { ask, draft, kept });
        Ok(())
    }

    /// Removes a mail from the list at once, before the server has done it. The next mail in the list is
    /// chosen.
    fn take_out(&mut self, folder: &str, uid: u32) {
        let client = &mut self.client;
        if client.letter.as_ref().is_some_and(|one| one.folder == folder && one.uid == uid) {
            client.letter = None;
        }
        client.focus = Some("list".into());
        if client.page.folder != folder {
            return;
        }
        if let Some(i) = client.page.mails.iter().position(|mail| mail.uid == uid) {
            client.page.mails.remove(i);
            client.page.total = client.page.total.saturating_sub(1);
            let next = client.page.mails.get(i).or(client.page.mails.last());
            client.at = next.map_or(0, |mail| mail.uid);
        }
    }

    fn mark(&mut self, folder: String, uid: u32, mark: Mark) {
        let client = &mut self.client;
        let letter = client.letter.as_mut().filter(|one| one.folder == folder && one.uid == uid);
        let listed =
            client.page.mails.iter_mut().find(|one| one.uid == uid).filter(|_| client.page.folder == folder);
        let flag = |seen: bool, starred: bool| if mark == Mark::Seen { !seen } else { !starred };
        let on = match (&letter, &listed) {
            (Some(one), _) => flag(one.seen, one.starred),
            (None, Some(one)) => flag(one.seen, one.starred),
            (None, None) => return,
        };
        if let Some(one) = letter {
            *(if mark == Mark::Seen { &mut one.seen } else { &mut one.starred }) = on;
        }
        if let Some(one) = listed {
            *(if mark == Mark::Seen { &mut one.seen } else { &mut one.starred }) = on;
        }
        self.ask(Job::Mark { folder, uid, mark, on });
    }

    fn look_around(&mut self, bar: &Bar) -> io::Result<()> {
        while let Some(came) = self.work.take_result() {
            match came {
                Came::Files(files) => {
                    if let Some(writing) = &mut self.client.writing {
                        writing.draft.files.extend(files);
                        // The fields are created again, so they need what the user has typed in them.
                        writing.opened = writing.draft.clone();
                        // The card only closed so that the user could choose the files.
                        writing.is_back = false;
                        self.client.focus = Some("attach".into());
                        self.open_card(bar)?;
                    }
                }
                Came::Picture(ask, i, file) => {
                    let letter = self.client.letter.as_mut().filter(|_| ask == self.letter);
                    if let Some(picture) = letter.and_then(|one| one.pictures.get_mut(i)) {
                        let says =
                            if let Picture::Away(_, says) = &*picture { says.clone() } else { String::new() };
                        *picture = file.map_or(Picture::Gone(says), Picture::Here);
                    }
                }
                Came::Used(uid, Used::Clicked) if self.has_card() => {
                    self.open_mail(INBOX, uid);
                    self.client.focus = Some("head".into());
                    self.open_card(bar)?;
                }
                Came::Used(_, Used::Clicked) => outside::open(&self.client_program(), ""),
                Came::Used(uid, Used::Replied(text)) => {
                    let ask = self.number();
                    self.wants.insert(ask, For::Reply(text));
                    self.ask(Job::Original { ask, folder: INBOX.into(), uid });
                }
            }
        }
        while let Some(done) = self.office.as_ref().and_then(Office::take) {
            self.done(bar, done)?;
        }
        if self.door == Door::Locked && now() >= self.looks {
            self.unlock(false);
        }
        Ok(())
    }

    fn done(&mut self, bar: &Bar, done: Done) -> io::Result<()> {
        match done {
            Done::Unlocking => self.door = Door::Opening,
            Done::Ready => {
                self.door = Door::Open;
                self.ask(Job::Unread);
                if self.is_open() {
                    self.enter();
                }
            }
            Done::Locked(Locked::Waiting) => self.door = Door::Locked,
            Done::Locked(Locked::Failed(why)) => self.door = Door::Failed(why),
            Done::Folders(folders) => self.client.folders = folders,
            Done::Unread { count, newest } => (self.unread, self.newest) = (count, newest),
            Done::List(ask, page) if ask == self.list => {
                self.client.loading = false;
                match page {
                    Ok(page) => self.take_page(page),
                    Err(e) => self.client.said = e,
                }
            }
            Done::Opened(ask, letter) if ask == self.letter => {
                self.client.opening = false;
                match letter {
                    Ok(letter) => self.take_letter(bar, *letter)?,
                    Err(e) => self.client.said = if e.is_empty() { self.t("the_message_is_gone") } else { e },
                }
            }
            Done::Original(ask, original) => self.take_original(bar, ask, original)?,
            Done::Sent(ask, result) => self.sent(ask, result),
            Done::Kept(id, result) => self.kept(&id, result),
            Done::GoOn(ask, saved) if ask == self.letter => self.go_on(bar, saved)?,
            Done::Moved(to, result) => {
                let done = if to == To::Archive { "archived" } else { "deleted" };
                self.client.said = match result {
                    Ok(()) => self.t(done),
                    Err(e) => {
                        // The mail is still there, so the list is read again.
                        self.read_list();
                        e
                    }
                };
            }
            Done::Saved(result) => {
                self.client.said = match result {
                    Ok(path) => {
                        let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
                        self.words.t("saved_to", &[("file", name.as_str().into())])
                    }
                    Err(e) => e,
                };
            }
            Done::Came(mails) => {
                if self.client.wanted.folder == INBOX {
                    self.client.news += mails.len();
                    // A screen reader may be reading the list aloud, so it doesn't change until the user asks
                    // for it.
                    if self.is_open() && !self.surroundings.screen_reader {
                        self.read_list();
                    }
                }
                mails.into_iter().for_each(|mail| self.tell(mail));
            }
            Done::Changed => {
                self.stale = true;
                self.ask(Job::Unread);
                if self.is_open() {
                    self.ask(Job::Folders);
                }
            }
            Done::Trouble(e) => {
                eprintln!("{e}");
                self.client.said = e;
            }
            Done::List(..) | Done::Opened(..) | Done::GoOn(..) => {}
        }
        Ok(())
    }

    /// Takes the mail that the user answers or forwards.
    fn take_original(
        &mut self,
        bar: &Bar,
        ask: u64,
        original: Result<(String, u32, Box<Original>), String>,
    ) -> io::Result<()> {
        let Some(what) = self.wants.remove(&ask) else { return Ok(()) };
        let own = self.account.as_ref().map(Account::address).unwrap_or_default();
        let (folder, uid, original) = match original {
            Ok((folder, uid, original)) => (folder, uid, original),
            Err(e) => {
                self.client.said = if e.is_empty() { self.t("the_message_is_gone") } else { e };
                return Ok(());
            }
        };
        let kind = if let For::Answer(kind) = &what { *kind } else { Kind::Reply };
        let mut draft = Draft::of(kind, &original, &own, &self.words, &self.clock);
        draft.of = (kind != Kind::Forward).then_some((folder, uid));
        match what {
            For::Answer(_) => {
                self.write(draft);
                self.open_card(bar)?;
            }
            For::Reply(text) => {
                draft.body = format!("{}{}", text.trim(), draft.body);
                let ask = self.number();
                self.quick.insert(ask, uid);
                self.ask(Job::Send { ask, draft: Box::new(draft), kept: Vec::new() });
            }
        }
        Ok(())
    }

    /// Goes on with a saved draft.
    fn go_on(&mut self, bar: &Bar, saved: Result<(Box<Draft>, String), String>) -> io::Result<()> {
        match saved {
            Ok((draft, id)) => {
                // If it is the one that the user is writing, what is there is newer.
                let is_here = |one: &Writing| one.kept.contains(&id);
                if !self.client.writing.as_ref().is_some_and(is_here) {
                    self.write(*draft);
                    if let Some(writing) = &mut self.client.writing
                        && letters::is_own_draft(&id)
                    {
                        writing.kept = vec![id];
                    }
                }
                self.open_card(bar)?;
            }
            Err(e) => self.client.said = if e.is_empty() { self.t("the_message_is_gone") } else { e },
        }
        Ok(())
    }

    fn take_page(&mut self, page: office::Page) {
        let client = &mut self.client;
        if page.from == 0 {
            client.page = page;
        } else {
            // New mail may have pushed the others down, so that some of them are already in the list.
            let there: BTreeSet<_> = client.page.mails.iter().map(|mail| mail.uid).collect();
            client.page.total = page.total;
            client.page.mails.extend(page.mails.into_iter().filter(|mail| !there.contains(&mail.uid)));
        }
        if !client.page.mails.iter().any(|mail| mail.uid == client.at) {
            client.at = client.page.mails.first().map_or(0, |mail| mail.uid);
        }
    }

    fn take_letter(&mut self, bar: &Bar, letter: Letter) -> io::Result<()> {
        if self.client.page.folder == letter.folder
            && let Some(mail) = self.client.page.mails.iter_mut().find(|mail| mail.uid == letter.uid)
        {
            mail.seen = true;
        }
        let trusted = self.trusted.contains(&letter.from.addr.to_lowercase());
        self.client.letter = Some(letter);
        if trusted {
            self.fetch_pictures();
        }
        // The keyboard focus moves to the mail if that is what the user asked for.
        if self.is_open() && self.is_about_the_letter() {
            self.open_card(bar)?;
        }
        Ok(())
    }

    fn why(&self, why: Unsent) -> String {
        match why {
            Unsent::Nobody => self.t("no_recipient"),
            Unsent::TooBig => self.t("the_attachments_are_over_25_mb"),
            Unsent::File(name, e) => {
                let values = [("basename", name.as_str().into()), ("strerror", e.as_str().into())];
                self.words.t("can_t_read", &values)
            }
            Unsent::Server(e) => e,
        }
    }

    /// Tells the user how saving a draft went.
    fn kept(&mut self, id: &str, result: Result<(), Unsent>) {
        let is_saved = result.is_ok();
        if let Some(left) = self.left.take_if(|one| one.kept.iter().any(|kept| kept == id))
            && !is_saved
            && self.client.writing.is_none()
        {
            // The user has left it, but it isn't lost: it is there again.
            self.client.writing = Some(Writing { opened: left.draft.clone(), leaves: None, ..left });
        }
        if let Some(writing) = &mut self.client.writing
            && let Some(i) = writing.kept.iter().position(|one| one == id)
        {
            if is_saved {
                writing.kept.drain(..i);
            } else {
                // It is tried again the next time the card closes.
                writing.saved = Draft::default();
            }
        }
        match result {
            // The question when the card opens says enough.
            Ok(()) if self.client.writing.as_ref().map_or(self.is_open(), |one| !one.is_back) => {
                self.client.said = self.t("saved_in_drafts")
            }
            Ok(()) => {}
            Err(why) => {
                let error = self.why(why);
                self.client.said = self.words.t("draft_not_saved", &[("error", error.as_str().into())]);
            }
        }
        self.drafts_changed();
    }

    /// Reads the list and the folders again, now or when the card opens, since the drafts aren't the same.
    fn drafts_changed(&mut self) {
        self.stale = true;
        if self.is_open() {
            self.ask(Job::Folders);
            let here = &self.client.wanted.folder;
            if self.client.folders.iter().any(|one| one.name == *here && one.role == Role::Drafts) {
                self.read_list();
            }
        }
    }

    fn sent(&mut self, ask: u64, result: Result<(), Unsent>) {
        let why = result.err().map(|why| self.why(why));
        if self.quick.remove(&ask).is_some() {
            if let Some(e) = why {
                let says = self.words.t("couldn_t_send_the_reply", &[("error", e.as_str().into())]);
                notice::show("mail-message-new", true, &self.t("mail"), &says);
            }
            return;
        }
        match why {
            None => {
                let was_kept = self.client.writing.take().is_some_and(|one| !one.kept.is_empty());
                if was_kept {
                    self.drafts_changed();
                }
                let focus = if self.client.letter.is_some() { "head" } else { "list" };
                self.client.focus = Some(focus.into());
                self.client.said = self.t("sent");
            }
            Some(e) => {
                if let Some(writing) = &mut self.client.writing {
                    writing.sending = false;
                }
                self.client.said = e;
                if !self.is_open() {
                    self.put_away();
                }
            }
        }
    }

    /// Shows a notification about a new mail. The user can write a reply in it.
    fn tell(&self, mail: Envelope) {
        let (title, uid) = (mail.from.who().to_owned(), mail.uid);
        let text = if mail.subject.is_empty() { self.t("no_subject") } else { mail.subject };
        let (app, open, reply) = (self.t("mail"), self.t("open"), self.t("reply"));
        let field = self.words.t("reply_to", &[("name", title.as_str().into())]);
        self.work.start_optional(move || {
            let notice = Notice {
                app: &app,
                icon: "mail-unread",
                entry: ENTRY,
                category: "email.arrived",
                title: &title,
                text: &notice::escape(&text),
                open: &open,
                reply: &reply,
                field: &field,
            };
            let used = notices::show(&notice).map_err(|e| eprintln!("a notification: {e}")).ok()?;
            used.map(|used| Came::Used(uid, used))
        });
    }

    fn show(&mut self, bar: &Bar) -> io::Result<()> {
        let address = self.account.as_ref().map(Account::address).unwrap_or_default();
        let shown = Shown {
            words: &self.words,
            clock: &self.clock,
            door: &self.door,
            address: &address,
            unread: self.unread,
            newest: &self.newest,
            client: &self.client,
            rows: self.rows,
        };
        let views = [(Part::Tab, shown.tab()), (Part::Peek, shown.peek()), (Part::Full, shown.client())];
        for instance in self.instances.keys() {
            for (part, view) in &views {
                let key = (instance.clone(), *part);
                if self.sent.get(&key) != Some(view) {
                    let place = Place::of(instance.clone());
                    bar.send(&FromPill::Show { place, part: *part, view: view.clone() })?;
                    self.sent.insert(key, view.clone());
                }
            }
        }
        Ok(())
    }
}
