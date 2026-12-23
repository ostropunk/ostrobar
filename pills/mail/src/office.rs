//! The mail server's side, beside the pill's own thread: one connection for what the user does, one that waits for new mail.

use crate::{
    account::{Account, Locked},
    contacts::{Contacts, WRITTEN_TO},
    imap::{Imap, Part, Say, after, decoded, quoted},
    letters::{Draft, Unsent},
    model::{Envelope, HEADERS, Letter, Original, Person, attached},
    wire::Trouble,
};
use gio::glib;
use ostrobar_pill::{Shelf, Waker};
use std::{
    collections::VecDeque,
    fs, io,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        mpsc::{Receiver, Sender, channel},
    },
    thread,
    time::Duration,
};

/// How long the server may take to answer, in seconds.
const PATIENCE: u32 = 60;
/// So long new mail is waited for before it's looked after anyway: some changes are never told.
const WAIT: Duration = Duration::from_secs(20 * 60);
/// Meanwhile the server is asked so often whether it's still there.
const SIGN: Duration = Duration::from_secs(5 * 60);
/// One that can't tell of new mail is asked so often.
const ASKED: Duration = Duration::from_secs(120);
/// So long after the connection is lost it's tried again.
const AGAIN: Duration = Duration::from_secs(30);
/// More than these aren't told of, when many come at once.
const TOLD: usize = 5;
/// The last mails that were opened are kept, whole.
const KEPT: usize = 12;
/// A list is read so many at a time.
pub const PAGE: usize = 60;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Role {
    Inbox,
    Starred,
    Important,
    Sent,
    Drafts,
    All,
    Junk,
    Trash,
    /// The user's own.
    #[default]
    Own,
}

/// What the server calls them.
const ROLES: [(&str, Role); 8] = [
    ("\\Inbox", Role::Inbox),
    ("\\Flagged", Role::Starred),
    ("\\Important", Role::Important),
    ("\\Sent", Role::Sent),
    ("\\Drafts", Role::Drafts),
    ("\\All", Role::All),
    ("\\Junk", Role::Junk),
    ("\\Trash", Role::Trash),
];

pub const INBOX: &str = "INBOX";

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Folder {
    pub name: String,
    pub label: String,
    pub role: Role,
    pub unread: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Filter {
    #[default]
    All,
    Unread,
    Starred,
    Attachments,
}

impl Filter {
    pub const ALL: [(Self, &'static str); 4] = [
        (Self::All, "all"),
        (Self::Unread, "unread_2"),
        (Self::Starred, "starred"),
        (Self::Attachments, "with_attachments"),
    ];

    /// For any server, and in Gmail's own words.
    fn search(self) -> (&'static str, &'static str) {
        match self {
            Self::All => ("ALL", ""),
            Self::Unread => ("UNSEEN", " is:unread"),
            Self::Starred => ("FLAGGED", " is:starred"),
            Self::Attachments => ("HEADER Content-Type multipart/mixed", " has:attachment"),
        }
    }
}

/// What a list is of.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Wanted {
    pub folder: String,
    pub query: String,
    pub filter: Filter,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Page {
    /// Where they are: what's searched for in all mail is in another folder than the one that's open.
    pub folder: String,
    pub total: usize,
    /// The first of these is so far down.
    pub from: usize,
    pub mails: Vec<Envelope>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    Seen,
    Starred,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum To {
    Archive,
    Trash,
}

/// What the user wants.
#[derive(Debug)]
pub enum Job {
    /// The password, and the first connection. `prompt`: they've asked for it themselves.
    Unlock {
        prompt: bool,
    },
    Folders,
    /// The newest unread in the inbox.
    Unread,
    /// `ask`: a number that comes back with it. `from`: how many there are already.
    List {
        ask: u64,
        wanted: Wanted,
        from: usize,
        count: usize,
    },
    Open {
        ask: u64,
        folder: String,
        uid: u32,
    },
    /// To answer it, or send it on.
    Original {
        ask: u64,
        folder: String,
        uid: u32,
    },
    Send {
        ask: u64,
        draft: Box<Draft>,
    },
    Mark {
        folder: String,
        uid: u32,
        mark: Mark,
        on: bool,
    },
    Move {
        folder: String,
        uid: u32,
        to: To,
    },
    Save {
        folder: String,
        uid: u32,
        part: usize,
        name: String,
        open: bool,
    },
}

/// What came of it.
#[derive(Debug)]
pub enum Done {
    Unlocking,
    Ready,
    Locked(Locked),
    Folders(Vec<Folder>),
    Unread {
        count: usize,
        newest: Vec<Envelope>,
    },
    List(u64, Result<Page, String>),
    Opened(u64, Result<Box<Letter>, String>),
    /// And where it is.
    Original(u64, Result<(String, u32, Box<Original>), String>),
    Sent(u64, Result<(), Unsent>),
    Moved(To, Result<(), String>),
    Saved(Result<PathBuf, String>),
    /// New mail came.
    Came(Vec<Envelope>),
    /// Something's another in the inbox.
    Changed,
    Trouble(String),
}

#[derive(Debug, Clone)]
struct Tell(Sender<Done>, Waker);

impl Tell {
    fn tell(&self, what: Done) {
        // (the pill is ending)
        let _ = self.0.send(what);
        self.1.wake();
    }
}

pub type Known = Arc<Mutex<Contacts>>;

pub fn locked(known: &Known) -> MutexGuard<'_, Contacts> {
    known.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The pill's end of it.
#[derive(Debug)]
pub struct Office {
    jobs: Sender<Job>,
    done: Receiver<Done>,
}

impl Office {
    pub fn start(account: Account, known: Known, shelf: Shelf, waker: Waker) -> Self {
        let ((jobs, come), (to, done)) = (channel(), channel());
        let tell = Tell(to, waker);
        // (made there: a connection stays in its thread)
        thread::spawn(move || {
            let clerk = Clerk {
                account,
                password: None,
                imap: None,
                folders: Vec::new(),
                raw: VecDeque::new(),
                known,
                shelf,
                opened: 0,
                tell,
            };
            clerk.work(&come);
        });
        Self { jobs, done }
    }

    pub fn ask(&self, job: Job) {
        if self.jobs.send(job).is_err() {
            eprintln!("the mail's thread is gone");
        }
    }

    pub fn take(&self) -> Option<Done> {
        self.done.try_recv().ok()
    }
}

struct Clerk {
    account: Account,
    password: Option<String>,
    imap: Option<Imap>,
    folders: Vec<Folder>,
    /// The last ones opened, as they are.
    raw: VecDeque<((String, u32), Vec<u8>)>,
    known: Known,
    /// The open mail's pictures.
    shelf: Shelf,
    opened: u64,
    tell: Tell,
}

fn said(e: &Trouble) -> String {
    e.to_string()
}

impl Clerk {
    fn work(mut self, jobs: &Receiver<Job>) {
        while let Ok(job) = jobs.recv() {
            let count =
                matches!(job, Job::Mark { mark: Mark::Seen, .. } | Job::Move { .. } | Job::Open { .. });
            match self.job(job) {
                Ok(Some(done)) => self.tell.tell(done),
                Ok(None) => {}
                Err(e) => self.tell.tell(Done::Trouble(said(&e))),
            }
            if count && let Ok(unread) = self.unread() {
                self.tell.tell(unread);
            }
        }
    }

    /// None: there's nothing to say.
    fn job(&mut self, job: Job) -> Result<Option<Done>, Trouble> {
        Ok(Some(match job {
            Job::Unlock { prompt } => return Ok(self.unlock(prompt)),
            Job::Folders => {
                self.read_folders()?;
                Done::Folders(self.folders.clone())
            }
            Job::Unread => self.unread()?,
            Job::List { ask, wanted, from, count } => {
                Done::List(ask, self.list(&wanted, from, count).map_err(|e| said(&e)))
            }
            Job::Open { ask, folder, uid } => {
                Done::Opened(ask, self.open(&folder, uid).map(Box::new).map_err(|e| said(&e)))
            }
            Job::Original { ask, folder, uid } => {
                let read = self.fetch(&folder, uid, false).map(|raw| Original::read(&raw));
                let read = read.map_err(|e| said(&e)).and_then(|read| read.ok_or_else(String::new));
                Done::Original(ask, read.map(|read| (folder, uid, Box::new(read))))
            }
            Job::Send { ask, draft } => Done::Sent(ask, self.send(&draft)),
            Job::Mark { folder, uid, mark, on } => {
                let flag = if mark == Mark::Seen { "\\Seen" } else { "\\Flagged" };
                self.mark(&folder, uid, flag, on)?;
                return Ok(None);
            }
            Job::Move { folder, uid, to } => {
                Done::Moved(to, self.move_to(&folder, uid, to).map_err(|e| said(&e)))
            }
            Job::Save { folder, uid, part, name, open } => {
                Done::Saved(self.save(&folder, uid, part, &name, open).map_err(|e| said(&e)))
            }
        }))
    }

    fn unlock(&mut self, prompt: bool) -> Option<Done> {
        if self.password.is_some() {
            return None;
        }
        if prompt {
            self.tell.tell(Done::Unlocking);
        }
        let password = match self.account.password(prompt) {
            Ok(password) => password,
            Err(why) => return Some(Done::Locked(why)),
        };
        let imap = match Imap::connect(&self.account.imap, &password, PATIENCE) {
            Ok(imap) => imap,
            Err(e) => return Some(Done::Locked(Locked::Failed(said(&e)))),
        };
        (self.imap, self.password) = (Some(imap), Some(password.clone()));
        let (account, known, tell) = (self.account.clone(), self.known.clone(), self.tell.clone());
        thread::spawn(move || watch(&account, &password, &known, &tell));
        Some(Done::Ready)
    }

    /// Once more over a new connection, when the one there was is gone.
    fn with<T>(&mut self, what: impl Fn(&mut Imap) -> Result<T, Trouble>) -> Result<T, Trouble> {
        for last in [false, true] {
            let imap = match &mut self.imap {
                Some(imap) => imap,
                none => {
                    let password = self.password.as_deref();
                    let password = password.ok_or_else(|| Trouble::Refused("locked".into()))?;
                    none.insert(Imap::connect(&self.account.imap, password, PATIENCE)?)
                }
            };
            match what(imap) {
                Err(Trouble::Lost(_)) if !last => self.imap = None,
                Err(Trouble::Lost(e)) => {
                    self.imap = None;
                    return Err(Trouble::Lost(e));
                }
                done => return done,
            }
        }
        Err(Trouble::Lost("no connection".into()))
    }

    fn read_folders(&mut self) -> Result<(), Trouble> {
        self.folders = self.with(|imap| {
            let all = imap.run("LIST \"\" \"*\"")?;
            let mut all: Vec<_> = all.iter().filter_map(|one| folder(one)).collect();
            // (not for all mail, the trash and so on: nobody counts those)
            for one in &mut all {
                if matches!(one.role, Role::Inbox | Role::Own | Role::Drafts) {
                    let status = imap.run(&format!("STATUS {} (UNSEEN)", quoted(&one.name)));
                    let status = match status {
                        Err(Trouble::Refused(_)) => continue,
                        other => other?,
                    };
                    let counts = status.iter().filter_map(|one| one.last()).map(Part::list);
                    let unseen = counts.filter_map(|counts| after(counts, "UNSEEN")?.text().parse().ok());
                    one.unread = unseen.max().unwrap_or(0);
                }
            }
            all.sort_by_key(|one| (one.role as u8, one.label.to_lowercase()));
            Ok(all)
        })?;
        Ok(())
    }

    fn folder_for(&mut self, role: Role) -> Result<String, Trouble> {
        if self.folders.is_empty() {
            self.read_folders()?;
        }
        let found = self.folders.iter().find(|one| one.role == role).map(|one| one.name.clone());
        found.ok_or_else(|| Trouble::Refused(format!("no folder for {role:?}")))
    }

    fn unread(&mut self) -> Result<Done, Trouble> {
        self.with(|imap| {
            imap.look_in(INBOX)?;
            let all = imap.search(&[Say::Plain("UNSEEN")])?;
            let (newest, _) = envelopes(imap, &all[..all.len().min(crate::PEEKED)])?;
            Ok(Done::Unread { count: all.len(), newest })
        })
    }

    fn list(&mut self, wanted: &Wanted, from: usize, count: usize) -> Result<Page, Trouble> {
        let query = wanted.query.trim();
        let gmail = !query.is_empty() && self.imap.as_ref().is_some_and(|imap| imap.can("X-GM-EXT-1"));
        // (Gmail searches all mail)
        let folder = if gmail { self.folder_for(Role::All)? } else { wanted.folder.clone() };
        let (any, own) = wanted.filter.search();
        let (page, people) = self.with(|imap| {
            imap.look_in(&folder)?;
            let words = format!("{query}{own}");
            let all = match query {
                "" => imap.search(&[Say::Plain(any)])?,
                _ if gmail => {
                    imap.search(&[Say::Plain("CHARSET UTF-8 X-GM-RAW "), Say::Own(words.as_bytes())])?
                }
                _ => {
                    let how = format!("CHARSET UTF-8 {any} TEXT ");
                    imap.search(&[Say::Plain(&how), Say::Own(query.as_bytes())])?
                }
            };
            let end = all.len().min(from + count);
            let (mails, people) = envelopes(imap, all.get(from..end).unwrap_or_default())?;
            Ok((Page { folder: folder.clone(), total: all.len(), from, mails }, people))
        })?;
        let mut known = locked(&self.known);
        known.learn(&people, 1);
        known.keep();
        Ok(page)
    }

    /// As it is on the server. `seen`: it's marked as read.
    fn fetch(&mut self, folder: &str, uid: u32, seen: bool) -> Result<Vec<u8>, Trouble> {
        let kept = self.raw.iter().find(|((its, n), _)| (its.as_str(), *n) == (folder, uid));
        if let Some((_, raw)) = kept.filter(|_| !seen) {
            return Ok(raw.clone());
        }
        let raw = self.with(|imap| {
            imap.select(folder, seen)?;
            let body = if seen { "BODY[]" } else { "BODY.PEEK[]" };
            let all = imap.run(&format!("UID FETCH {uid} ({body})"))?;
            let found =
                all.iter().filter_map(|one| after(one, "FETCH")).find_map(|one| after(one.list(), "BODY[]"));
            match found {
                Some(Part::Text(raw)) => Ok(raw.clone()),
                _ => Err(Trouble::Refused(String::new())),
            }
        })?;
        self.raw.retain(|((its, n), _)| (its.as_str(), *n) != (folder, uid));
        self.raw.push_back(((folder.into(), uid), raw.clone()));
        if self.raw.len() > KEPT {
            self.raw.pop_front();
        }
        Ok(raw)
    }

    fn open(&mut self, folder: &str, uid: u32) -> Result<Letter, Trouble> {
        let raw = self.fetch(folder, uid, true)?;
        self.opened += 1;
        self.shelf.clear();
        let name = self.opened.to_string();
        let read = Letter::read(&raw, &self.shelf, &name).ok_or_else(|| Trouble::Refused(String::new()))?;
        let starred = self.with(|imap| {
            let all = imap.run(&format!("UID FETCH {uid} (FLAGS)"))?;
            let flags = all.iter().filter_map(|one| after(after(one, "FETCH")?.list(), "FLAGS"));
            Ok(flags.flat_map(Part::list).any(|flag| flag.is("\\Flagged")))
        })?;
        Ok(Letter { folder: folder.into(), uid, seen: true, starred, ..read })
    }

    fn mark(&mut self, folder: &str, uid: u32, flag: &str, on: bool) -> Result<(), Trouble> {
        let sign = if on { '+' } else { '-' };
        self.with(|imap| {
            imap.select(folder, true)?;
            imap.run(&format!("UID STORE {uid} {sign}FLAGS ({flag})")).map(|_| ())
        })
    }

    fn move_to(&mut self, folder: &str, uid: u32, to: To) -> Result<(), Trouble> {
        let trash = self.folder_for(Role::Trash)?;
        // (in the trash already: it's gone for good)
        if to == To::Trash && folder == trash {
            return self.with(|imap| {
                imap.select(folder, true)?;
                imap.run(&format!("UID STORE {uid} +FLAGS (\\Deleted)"))?;
                // (only that one, where the server can)
                let gone = if imap.can("UIDPLUS") { format!("UID EXPUNGE {uid}") } else { "EXPUNGE".into() };
                imap.run(&gone).map(|_| ())
            });
        }
        let there = match to {
            To::Trash => trash,
            // (out of the inbox: in Gmail it's in all mail, with its other labels)
            To::Archive => self.folder_for(Role::All).or_else(|_| self.archive())?,
        };
        self.with(|imap| {
            imap.select(folder, true)?;
            imap.run(&format!("UID MOVE {uid} {}", quoted(&there))).map(|_| ())
        })
    }

    /// A folder for what's kept, on a server without one for all mail.
    fn archive(&self) -> Result<String, Trouble> {
        let found = self.folders.iter().find(|one| one.name.to_lowercase().ends_with("archive"));
        found
            .map(|one| one.name.clone())
            .ok_or_else(|| Trouble::Refused("no folder for All, and no Archive".into()))
    }

    fn send(&mut self, draft: &Draft) -> Result<(), Unsent> {
        let password = self.password.clone().unwrap_or_default();
        let mail = draft.send(&self.account, &password)?;
        // (it's sent: what goes wrong after that is only said in the log)
        let gmail = self.imap.as_ref().is_some_and(|imap| imap.can("X-GM-EXT-1"));
        if !gmail {
            let kept = self.folder_for(Role::Sent).and_then(|sent| {
                let command = format!("APPEND {} (\\Seen) ", quoted(&sent));
                self.with(|imap| imap.command(&[Say::Plain(&command), Say::Own(&mail)]).map(|_| ()))
            });
            kept.unwrap_or_else(|e| eprintln!("sent, but it isn't kept among the sent ones: {e}"));
        }
        if let Some((folder, uid)) = &draft.of {
            let marked = self.mark(folder, *uid, "\\Answered", true);
            marked.unwrap_or_else(|e| eprintln!("sent, but not marked as answered: {e}"));
        }
        let mut known = locked(&self.known);
        known.learn(&draft.recipients(), WRITTEN_TO);
        known.keep();
        Ok(())
    }

    fn save(
        &mut self,
        folder: &str,
        uid: u32,
        part: usize,
        name: &str,
        open: bool,
    ) -> Result<PathBuf, Trouble> {
        let raw = self.fetch(folder, uid, false)?;
        let file = attached(&raw, part).ok_or_else(|| Trouble::Refused("no such attachment".into()))?;
        let home = || glib::home_dir().join("Downloads");
        let there = glib::user_special_dir(glib::UserDirectory::Downloads).unwrap_or_else(home);
        let path = put(&there, name, &file)?;
        if open {
            ostrobar_pill::launch(&["xdg-open", &path.to_string_lossy()]);
        }
        Ok(path)
    }
}

/// A file of that name, or "name (1)" when there is one. (The name is the sender's: it's only a name.)
fn put(folder: &Path, name: &str, what: &[u8]) -> io::Result<PathBuf> {
    fs::create_dir_all(folder)?;
    let name: String = name.chars().map(|c| if c == '/' || c.is_control() { '_' } else { c }).collect();
    let name = name.trim_start_matches('.').trim();
    let name = Path::new(if name.is_empty() { "attachment" } else { name });
    let (stem, end) = (name.file_stem().unwrap_or_default(), name.extension());
    let end = end.map(|end| format!(".{}", end.to_string_lossy())).unwrap_or_default();
    for n in 0.. {
        let more = if n == 0 { String::new() } else { format!(" ({n})") };
        let path = folder.join(format!("{}{more}{end}", stem.to_string_lossy()));
        match fs::File::create_new(&path) {
            Ok(mut file) => return io::Write::write_all(&mut file, what).map(|()| path),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e),
        }
    }
    Err(io::Error::other("no name is free"))
}

/// `LIST (\HasNoChildren \Sent) "/" "Sent"`
fn folder(answer: &[Part]) -> Option<Folder> {
    let [what, flags, between, name] = answer else { return None };
    if !what.is("LIST") || flags.list().iter().any(|f| f.is("\\Noselect") || f.is("\\NonExistent")) {
        return None;
    }
    let name = name.text();
    let own = |flag: &Part| ROLES.iter().find(|(its, _)| flag.is(its)).map(|(_, role)| *role);
    let role = if name.eq_ignore_ascii_case(INBOX) {
        Role::Inbox
    } else {
        flags.list().iter().find_map(own).unwrap_or_default()
    };
    let label = decoded(&name);
    let label = label.strip_prefix(&format!("[Gmail]{}", between.text())).unwrap_or(&label).to_owned();
    Some(Folder { name, label, role, unread: 0 })
}

/// Them in that order, and everybody that's named in them.
fn envelopes(imap: &mut Imap, uids: &[u32]) -> Result<(Vec<Envelope>, Vec<Person>), Trouble> {
    if uids.is_empty() {
        return Ok((Vec::new(), Vec::new()));
    }
    let those = uids.iter().map(ToString::to_string).collect::<Vec<_>>().join(",");
    let all = imap.run(&format!("UID FETCH {those} (UID FLAGS BODY.PEEK[HEADER.FIELDS ({HEADERS})])"))?;
    let (mut mails, mut people) = (Vec::new(), Vec::new());
    for one in all.iter().filter_map(|one| after(one, "FETCH")).map(Part::list) {
        let Some(uid) = after(one, "UID").and_then(|uid| uid.text().parse().ok()) else { continue };
        let flags: Vec<_> =
            after(one, "FLAGS").map(Part::list).unwrap_or_default().iter().map(Part::text).collect();
        let at =
            one.iter().position(|part| matches!(part, Part::Word(word) if word.starts_with("BODY[HEADER")));
        let Some(Part::Text(headers)) = at.and_then(|at| one.get(at + 1)) else { continue };
        let (mail, others) = Envelope::read(uid, &flags, headers);
        people.extend([mail.from.clone()].into_iter().chain(mail.to.clone()).chain(others));
        mails.push(mail);
    }
    people.retain(|one| !one.addr.is_empty());
    mails.sort_by_key(|mail| uids.iter().position(|uid| *uid == mail.uid));
    mails.dedup_by_key(|mail| mail.uid);
    Ok((mails, people))
}

/// New mail, for as long as the pill is there.
fn watch(account: &Account, password: &str, known: &Known, tell: &Tell) {
    let mut last = None;
    loop {
        if let Err(e) = follow(account, password, known, tell, &mut last) {
            eprintln!("the connection that waits for new mail: {e}");
        }
        thread::sleep(AGAIN);
    }
}

fn follow(
    account: &Account,
    password: &str,
    known: &Known,
    tell: &Tell,
    last: &mut Option<u32>,
) -> Result<(), Trouble> {
    let mut imap = Imap::connect(&account.imap, password, PATIENCE)?;
    imap.select(INBOX, false)?;
    loop {
        imap.has_more = false;
        // (in this order: one that comes in between is among the unseen, and counted with them)
        let all = imap.search(&[Say::Plain("ALL")])?;
        let unseen = imap.search(&[Say::Plain("UNSEEN")])?;
        let top = all.first().max(unseen.first()).copied().unwrap_or(0);
        if let Some(last) = last.filter(|last| top > *last) {
            let new: Vec<_> = unseen.into_iter().filter(|uid| *uid > last).take(TOLD).collect();
            let (mails, people) = envelopes(&mut imap, &new)?;
            locked(known).learn(&people, 1);
            if !mails.is_empty() {
                tell.tell(Done::Came(mails));
            }
        }
        // (never back: one that's moved out doesn't make an older one new)
        *last = Some(last.unwrap_or(0).max(top));
        tell.tell(Done::Changed);
        if imap.can("IDLE") {
            imap.wait(WAIT, SIGN)?;
        } else {
            thread::sleep(ASKED);
            imap.run("NOOP")?;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folders_and_what_they_are_for() {
        let text = |text: &str| Part::Text(text.into());
        let word = |word: &str| Part::Word(word.into());
        let read = |flags: &[&str], name: &str| {
            folder(&[
                word("LIST"),
                Part::List(flags.iter().map(|f| word(f)).collect()),
                text("/"),
                text(name),
            ])
        };
        let sent = read(&["\\HasNoChildren", "\\Sent"], "[Gmail]/Skickat").expect("a folder");
        assert_eq!(
            (sent.label.as_str(), sent.role, sent.name.as_str()),
            ("Skickat", Role::Sent, "[Gmail]/Skickat")
        );
        assert_eq!(read(&[], "inbox").map(|one| one.role), Some(Role::Inbox));
        assert_eq!(read(&[], "Bills/2026").map(|one| one.role), Some(Role::Own));
        assert!(read(&["\\Noselect"], "[Gmail]").is_none());
    }

    #[test]
    fn a_file_never_goes_over_another_or_elsewhere() {
        let folder = std::env::temp_dir().join(format!("ostrobar-mail-{}", std::process::id()));
        let name = |name: &str| {
            put(&folder, name, b"x").map(|path| path.strip_prefix(&folder).map(Path::to_path_buf))
        };
        let all: Vec<_> = ["a.pdf", "a.pdf", "../../.b", "/etc/c", ".."].iter().map(|n| name(n)).collect();
        let all: Vec<_> =
            all.into_iter().map(|one| one.expect("written").expect("inside").display().to_string()).collect();
        assert_eq!(all, ["a.pdf", "a (1).pdf", "_.._.b", "_etc_c", "attachment"]);
        fs::remove_dir_all(folder).expect("removed");
    }
}
