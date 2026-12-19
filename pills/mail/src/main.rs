//! The unread mails' number, and a whole mail client for one account.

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
use model::{Envelope, Letter, Picture};
use office::{Done, Filter, INBOX, Job, Known, Mark, Office, PAGE, To, Wanted, locked};
use ostrobar_bus::{
    files,
    notices::{self, Notice, Used},
};
use ostrobar_pill::{Bar, Clock, Next, Settings, Shelf, Waker, Words, Work, file, notice, now, web, words};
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
use view::{Client, Door, Shown, Writing};

const COMMANDS: [&str; 4] = ["toggle", "compose", "fullscreen", "unlock"];
const NOTICES: &str = "mail.notices";
const COMPOSE: &str = "mail.compose";
/// The question other pills' notices come with.
const NOTICE: &str = "notice";
/// What our notifications are known by.
const ENTRY: &str = "ostrobar-mail";
/// So many of the newest unread are in the peek.
const PEEKED: usize = 8;
/// While the keyring is locked it's looked at this often, in ms: nobody's asked anything.
const LOOKS: i64 = 20_000;
/// More of a mail's pictures aren't fetched from the web.
const PICTURES: usize = 40;

/// What came of something else than the mail server.
enum Came {
    Files(Vec<PathBuf>),
    /// From the web, for the open mail with this number: which, and its file.
    Picture(u64, usize, Option<PathBuf>),
    /// One of our notifications.
    Used(u32, Used),
}

/// What a mail is asked for.
enum For {
    Answer(Kind),
    /// Written in a notification.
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
    shelf: Shelf,
    account: Option<Account>,
    office: Option<Office>,
    known: Known,
    /// Whose pictures are shown without asking.
    trusted: BTreeSet<String>,
    door: Door,
    looks: i64,
    unread: usize,
    newest: Vec<Envelope>,
    client: Client,
    open: HashMap<Place, Part>,
    rows: u16,
    /// Counts what's asked for: an answer to something older isn't wanted any more.
    asked: u64,
    list: u64,
    letter: u64,
    /// The list isn't as the server has it any more.
    stale: bool,
    wants: HashMap<u64, For>,
    /// The quick answers being sent.
    quick: HashMap<u64, u32>,
    sent: HashMap<(String, Part), View>,
}

fn main() -> io::Result<()> {
    if files::chooses_apart() {
        return Ok(());
    }
    // (before there's a password in it)
    ostrobar_pill::private();
    let mut bar = Bar::connect();
    let surroundings = Surroundings::default();
    let waker = bar.waker()?;
    let mut pill = Pill {
        words: words(&surroundings),
        clock: Clock::new(&surroundings, &Settings::default()),
        surroundings,
        instances: BTreeMap::new(),
        folder: PathBuf::new(),
        work: Work::new(waker.clone()),
        waker,
        shelf: Shelf::new("mail"),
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
        quick: HashMap::new(),
        sent: HashMap::new(),
    };
    loop {
        match bar.next_by(pill.next())? {
            Next::End => return Ok(()),
            Next::Time => pill.look_around(&bar)?,
            Next::Message(message) => pill.hear(&bar, *message)?,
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

    /// It's on a bar, not only a service.
    fn has_card(&self) -> bool {
        !self.surroundings.service && !self.instances.is_empty()
    }

    fn next(&self) -> Option<i64> {
        matches!(self.door, Door::Locked).then_some(self.looks)
    }

    fn greet(&mut self, bar: &Bar, surroundings: Surroundings) -> io::Result<()> {
        self.words = words(&surroundings);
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

    /// The account, when there's one by now.
    fn look_for_account(&mut self) {
        if self.office.is_some() {
            return;
        }
        let Some(account) = account::read() else { return };
        *locked(&self.known) = Contacts::read(&self.folder, &account.address());
        let (known, shelf, waker) = (self.known.clone(), self.shelf.clone(), self.waker.clone());
        self.office = Some(Office::start(account.clone(), known, shelf, waker));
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
                    // (the mail it was opened for came before the card was there)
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
                // (only while the envelope shows them)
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
                file::keep(&self.folder.join("pictures.json"), &self.trusted);
            }
            _ => {}
        }
        Ok(())
    }

    fn is_open(&self) -> bool {
        self.open.values().any(|part| *part == Part::Full)
    }

    /// The keyboard is to be on the open mail.
    fn is_about_the_letter(&self) -> bool {
        self.client.writing.is_none() && self.client.focus.as_deref() == Some("head")
    }

    /// The client is opened.
    fn enter(&mut self) {
        if self.door == Door::Open && (self.stale || self.client.news > 0) {
            self.read_list();
            self.ask(Job::Folders);
        }
    }

    /// The card, with the keyboard where the view says.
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

    /// Another draft in the client. One that has something in it already isn't lost: it's gone on with.
    fn write(&mut self, draft: Draft) {
        let before = self.client.writing.take();
        let goes_on = before.filter(|one| draft.is_empty() && !one.draft.is_empty());
        let writing =
            goes_on.unwrap_or_else(|| Writing { with_cc: !draft.cc.is_empty(), draft, ..Writing::default() });
        self.client.round += 1;
        let round = self.client.round;
        let first = if writing.draft.to.is_empty() { "to" } else { "body" };
        self.client.focus = Some(format!("{first}:{round}"));
        self.client.said.clear();
        self.client.writing = Some(Writing { opened: writing.draft.clone(), round, ..writing });
    }

    fn read_list(&mut self) {
        // (as many as there were: it isn't cut short under the user)
        let count = self.client.page.mails.len().max(PAGE);
        self.ask_for_list(0, count);
    }

    fn ask_for_list(&mut self, from: usize, count: usize) {
        self.list = self.number();
        self.client.loading = true;
        (self.stale, self.client.news) = (false, if from == 0 { 0 } else { self.client.news });
        self.ask(Job::List { ask: self.list, wanted: self.client.wanted.clone(), from, count });
    }

    /// Another folder, filter or search.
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

    /// The one the keys mean: the open one, else the one they're on in the list.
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
                    self.client.focus = Some("head".into());
                    self.open_mail(&folder, uid);
                }
            }
            "more" => self.ask_for_list(self.client.page.mails.len(), PAGE),
            "link" => {
                if let Some(link) = number.and_then(|i| self.links().nth(i)) {
                    self.follow(bar, &link)?;
                }
            }
            "file" | "save" => self.save(number, what == "file"),
            "pictures" => self.fetch_pictures(),
            "always" => {
                if let Some(letter) = &self.client.letter {
                    self.trusted.insert(letter.from.addr.to_lowercase());
                    file::keep(&self.folder.join("pictures.json"), &self.trusted);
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
                self.send();
            }
            "cancel" => {
                self.client.writing = None;
                let focus = if self.client.letter.is_some() { "head" } else { "list" };
                self.client.focus = Some(focus.into());
                self.open_card(bar)?;
            }
            _ => self.press(bar, place, what, None)?,
        }
        Ok(())
    }

    /// What has a key, and often a button too.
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
            "compose" => {
                self.write(Draft::default());
                self.open_card(bar)?;
            }
            "archive" | "delete" => {
                let to = if action == "archive" { To::Archive } else { To::Trash };
                if let Some((folder, uid)) = meant {
                    self.take_out(&folder, uid);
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

    /// Where the open mail's links go, in their order.
    fn links(&self) -> impl Iterator<Item = String> {
        let letter = self.client.letter.as_ref();
        let pieces = letter.map(|one| html::pieces(&one.body, &one.links)).unwrap_or_default();
        pieces.into_iter().filter_map(|piece| match piece {
            html::Piece::Link(_, to) => Some(to),
            _ => None,
        })
    }

    /// The first in one of its paragraphs, by the view's number.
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
                web::open(link);
                self.close(bar)
            }
        }
    }

    fn close(&self, bar: &Bar) -> io::Result<()> {
        self.open.keys().try_for_each(|place| bar.close_for_window(place))
    }

    fn save(&mut self, part: Option<usize>, open: bool) {
        let letter = self.client.letter.as_ref();
        let file = letter.and_then(|one| one.attachments.iter().find(|file| Some(file.part) == part));
        if let (Some(letter), Some(file)) = (letter, file) {
            let (folder, uid, name) = (letter.folder.clone(), letter.uid, file.name.clone());
            self.ask(Job::Save { folder, uid, part: file.part, name, open });
        }
    }

    /// Those on the web. Their senders learn that the mail is read: only when the user wants them.
    fn fetch_pictures(&mut self) {
        let Some(letter) = &self.client.letter else { return };
        for (i, picture) in letter.pictures.iter().enumerate().take(PICTURES) {
            let Picture::Away(address, _) = picture else { continue };
            let (ask, shelf, address) = (self.letter, self.shelf.clone(), address.clone());
            self.work.start(move || {
                let got = shelf.put(&format!("web-{ask}-{i}"), |path| {
                    let agent = web::agent("mail");
                    web::save(&address, &agent, path).map_err(|e| io::Error::other(format!("{e:?}")))
                });
                Came::Picture(ask, i, got.map_err(|e| eprintln!("a picture from the web: {e}")).ok())
            });
        }
    }

    fn typed(&mut self, field: &str, text: String) {
        let Some(writing) = &mut self.client.writing else { return };
        let draft = &mut writing.draft;
        match field {
            "subject" => draft.subject = text,
            "body" => draft.body = text,
            _ => {
                // (what comes after the last comma is being typed)
                let last = text.rsplit(',').next().unwrap_or_default().to_owned();
                writing.people = locked(&self.known).like(&last);
                writing.in_cc = field == "cc";
                if writing.in_cc { draft.cc = text } else { draft.to = text }
            }
        }
        if matches!(field, "subject" | "body") {
            writing.people.clear();
        }
    }

    /// A suggestion instead of what was typed of it.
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

    fn send(&mut self) {
        let ask = self.number();
        let Some(writing) = &mut self.client.writing else { return };
        if writing.sending {
            return;
        }
        if writing.draft.recipients().is_empty() {
            self.client.said = self.t("add_a_recipient");
            return;
        }
        writing.sending = true;
        let draft = Box::new(writing.draft.clone());
        self.client.said.clear();
        self.ask(Job::Send { ask, draft });
    }

    /// Gone from the list, as it will be on the server; the keys go to the next.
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
        while let Some(came) = self.work.take() {
            match came {
                Came::Files(files) => {
                    if let Some(writing) = &mut self.client.writing {
                        writing.draft.files.extend(files);
                        // (its fields are made anew, with what's typed in them)
                        writing.opened = writing.draft.clone();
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
            Done::Original(ask, original) => {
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
                        self.ask(Job::Send { ask, draft: Box::new(draft) });
                    }
                }
            }
            Done::Sent(ask, result) => self.sent(ask, result),
            Done::Moved(to, result) => {
                let done = if to == To::Archive { "archived" } else { "deleted" };
                self.client.said = match result {
                    Ok(()) => self.t(done),
                    Err(e) => {
                        // (it's still there)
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
                    // (a list that's being read aloud keeps still until it's asked for)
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
            Done::List(..) | Done::Opened(..) => {}
        }
        Ok(())
    }

    fn take_page(&mut self, page: office::Page) {
        let client = &mut self.client;
        if page.from == 0 {
            client.page = page;
        } else {
            // (new mail may have moved them all on by some)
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
        // (the keyboard goes to it, when it's it the user asked for)
        if self.is_open() && self.is_about_the_letter() {
            self.open_card(bar)?;
        }
        Ok(())
    }

    fn sent(&mut self, ask: u64, result: Result<(), Unsent>) {
        let why = result.err().map(|why| match why {
            Unsent::Nobody => self.t("no_recipient"),
            Unsent::TooBig => self.t("the_attachments_are_over_25_mb"),
            Unsent::File(name, e) => {
                let values = [("basename", name.as_str().into()), ("strerror", e.as_str().into())];
                self.words.t("can_t_read", &values)
            }
            Unsent::Server(e) => e,
        });
        if self.quick.remove(&ask).is_some() {
            if let Some(e) = why {
                let says = self.words.t("couldn_t_send_the_reply", &[("error", e.as_str().into())]);
                notice::tell("mail-message-new", true, &self.t("mail"), &says);
            }
            return;
        }
        match why {
            None => {
                self.client.writing = None;
                let focus = if self.client.letter.is_some() { "head" } else { "list" };
                self.client.focus = Some(focus.into());
                self.client.said = self.t("sent");
            }
            Some(e) => {
                if let Some(writing) = &mut self.client.writing {
                    writing.sending = false;
                }
                self.client.said = e;
            }
        }
    }

    /// New mail as a notification, that can be answered in it.
    fn tell(&self, mail: Envelope) {
        let (title, uid) = (mail.from.who().to_owned(), mail.uid);
        let text = if mail.subject.is_empty() { self.t("no_subject") } else { mail.subject };
        let (app, open, reply) = (self.t("mail"), self.t("open"), self.t("reply"));
        let field = self.words.t("reply_to", &[("name", title.as_str().into())]);
        self.work.start_maybe(move || {
            let notice = Notice {
                app: &app,
                icon: "mail-unread",
                entry: ENTRY,
                category: "email.arrived",
                title: &title,
                text: &notice::plain(&text),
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
