//! Talks to the mail server on threads of its own, so that the pill doesn't have to wait. One connection does
//! what the user asks for, and another waits for new mail.

use crate::{
    account::{Account, Locked},
    contacts::{Contacts, WRITTEN_TO},
    imap::{Imap, Part, Say, after, decoded, quoted},
    letters::{Draft, Unsent, is_own_draft},
    model::{Envelope, HEADERS, Letter, Original, Person, attached},
    wire::Trouble,
};
use gio::glib;
use ostrobar_pill::{RuntimeFolder, Waker};
use std::{
    cell::Cell,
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
/// The longest time to wait for news before the mail is checked anyway. Servers don't tell about every
/// change.
const WAIT: Duration = Duration::from_secs(20 * 60);
/// How often the server has to show that it is still there during that time.
const SIGN: Duration = Duration::from_secs(5 * 60);
/// How often to check for new mail on a server that can't tell about it by itself.
const ASKED: Duration = Duration::from_secs(120);
/// How long to wait before connecting again after the connection was lost.
const AGAIN: Duration = Duration::from_secs(30);
/// The most new mails that the user is told about when many come at once.
const TOLD: usize = 5;
/// The number of mails that are kept whole in memory, so that they don't have to be fetched again.
const KEPT: usize = 12;
/// The number of mails in each part of a list that is read.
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
    /// One of the user's own folders.
    #[default]
    Own,
}

/// The server's names for the special folders.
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
/// The usual name of the folder for drafts.
const DRAFTS: &str = "Drafts";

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

    /// Returns what to search for: first in standard IMAP, and then in Gmail's own search language.
    fn search(self) -> (&'static str, &'static str) {
        match self {
            Self::All => ("ALL", ""),
            Self::Unread => ("UNSEEN", " is:unread"),
            Self::Starred => ("FLAGGED", " is:starred"),
            Self::Attachments => ("HEADER Content-Type multipart/mixed", " has:attachment"),
        }
    }
}

/// What a list should contain.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Wanted {
    pub folder: String,
    pub query: String,
    pub filter: Filter,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Page {
    /// The folder that the mails are in. When Gmail searches all mail, this isn't the folder that the user
    /// has open.
    pub folder: String,
    pub total: usize,
    /// The position of the first of these mails in the whole list.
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

/// Something that the user wants done.
#[derive(Debug)]
pub enum Job {
    /// Gets the password and connects for the first time. With `prompt`, the user has asked for it.
    Unlock {
        prompt: bool,
    },
    Folders,
    /// Counts the unread mails in the inbox and reads the newest of them.
    Unread,
    /// Reads a part of a list. `ask` is a number that comes back with the answer, and `from` is how many
    /// mails to skip.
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
    /// Reads a mail to answer or forward it.
    Original {
        ask: u64,
        folder: String,
        uid: u32,
    },
    /// Sends a mail. `kept` has the ids of the drafts of it that are saved on the server, which are then
    /// removed.
    Send {
        ask: u64,
        draft: Box<Draft>,
        kept: Vec<String>,
    },
    /// Saves a draft on the server with this id, and then removes the older ones of the same mail.
    Keep {
        draft: Box<Draft>,
        id: String,
        old: Vec<String>,
    },
    /// Moves the drafts with these ids to the trash.
    Discard(Vec<String>),
    /// Reads a saved draft, to go on writing it.
    GoOn {
        ask: u64,
        folder: String,
        uid: u32,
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
        part: u32,
        name: String,
        open: bool,
    },
}

/// The result of a job, or news from the server.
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
    /// The folder and the number of the mail, and what is needed from it.
    Original(u64, Result<(String, u32, Box<Original>), String>),
    Sent(u64, Result<(), Unsent>),
    /// A draft has been saved under this id.
    Kept(String, Result<(), Unsent>),
    /// A saved draft, and its id.
    GoOn(u64, Result<(Box<Draft>, String), String>),
    Moved(To, Result<(), String>),
    Saved(Result<PathBuf, String>),
    /// New mail has come.
    Came(Vec<Envelope>),
    /// Something has changed in the inbox.
    Changed,
    Trouble(String),
}

#[derive(Debug, Clone)]
struct Tell(Sender<Done>, Waker);

impl Tell {
    fn tell(&self, what: Done) {
        // This only fails when the pill is about to end.
        let _ = self.0.send(what);
        self.1.wake();
    }
}

pub type Known = Arc<Mutex<Contacts>>;

pub fn locked(known: &Known) -> MutexGuard<'_, Contacts> {
    known.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The pill's connection to the thread that does the jobs.
#[derive(Debug)]
pub struct Office {
    jobs: Sender<Job>,
    done: Receiver<Done>,
}

impl Office {
    pub fn start(
        account: Account,
        known: Known,
        shelf: RuntimeFolder,
        files: RuntimeFolder,
        waker: Waker,
    ) -> Self {
        let ((jobs, come), (to, done)) = (channel(), channel());
        let tell = Tell(to, waker);
        // The clerk is created in the new thread, because a connection can't be moved between threads.
        thread::spawn(move || {
            let clerk = Clerk {
                account,
                password: None,
                imap: None,
                folders: Vec::new(),
                raw: VecDeque::new(),
                known,
                shelf,
                files,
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
    /// The mails that were opened last, by folder and number, as the server sent them.
    raw: VecDeque<((String, u32), Vec<u8>)>,
    known: Known,
    /// The files with the open mail's pictures.
    shelf: RuntimeFolder,
    /// The attachments of the drafts that the user goes on writing.
    files: RuntimeFolder,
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

    /// Does a job. Returns `None` if there is nothing to report.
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
            Job::Send { ask, draft, kept } => Done::Sent(ask, self.send(&draft, &kept)),
            Job::Keep { draft, id, old } => {
                let kept = self.keep_draft(&draft, &id, &old);
                Done::Kept(id, kept)
            }
            Job::Discard(ids) => {
                self.remove_drafts(&ids, true);
                return Ok(None);
            }
            Job::GoOn { ask, folder, uid } => Done::GoOn(ask, self.go_on(&folder, uid).map_err(|e| said(&e))),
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

    /// Does something with the connection. If the connection has been lost, it connects and tries once more.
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
            // The unread mails aren't counted in the other folders, such as all mail or the trash, because
            // nobody needs that number.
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
            // Not all servers say what their folders are for.
            if !all.iter().any(|one| one.role == Role::Drafts)
                && let Some(named) = all.iter_mut().find(|one| one.label.eq_ignore_ascii_case(DRAFTS))
            {
                named.role = Role::Drafts;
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
        let gmail = !query.is_empty() && self.is_gmail()?;
        // Gmail searches all mail, not only the open folder.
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

    /// Returns a mail as it is on the server. With `seen`, it is also marked as read.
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
        // The mail is already in the trash, so it is deleted for good.
        if to == To::Trash && folder == trash {
            return self.with(|imap| {
                // If the server can, only this mail is deleted. Otherwise, so is everything in the folder
                // that is marked for it.
                erase(imap, folder, uid)
            });
        }
        let there = match to {
            To::Trash => trash,
            // To archive a mail is to move it out of the inbox. In Gmail it is then in the folder for all
            // mail, and keeps its other labels.
            To::Archive => self.folder_for(Role::All).or_else(|_| self.archive())?,
        };
        self.with(|imap| {
            imap.select(folder, true)?;
            imap.run(&format!("UID MOVE {uid} {}", quoted(&there))).map(|_| ())
        })
    }

    /// Returns the folder for archived mail, on a server that has no folder for all mail.
    fn archive(&self) -> Result<String, Trouble> {
        let found = self.folders.iter().find(|one| one.name.to_lowercase().ends_with("archive"));
        found
            .map(|one| one.name.clone())
            .ok_or_else(|| Trouble::Refused("no folder for All, and no Archive".into()))
    }

    /// Whether the server is Gmail's. It connects first if there is no connection, because only the server
    /// can tell.
    fn is_gmail(&mut self) -> Result<bool, Trouble> {
        self.with(|imap| Ok(imap.can("X-GM-EXT-1")))
    }

    /// Saves a mail that was sent in the folder for sent mails. Gmail does that by itself.
    fn keep_sent(&mut self, mail: &[u8]) -> Result<(), Trouble> {
        if self.is_gmail()? {
            return Ok(());
        }
        let folder = self.folder_for(Role::Sent)?;
        self.put_in(&folder, "\\Seen", mail)
    }

    fn put_in(&mut self, folder: &str, flags: &str, mail: &[u8]) -> Result<(), Trouble> {
        let is_again = Cell::new(false);
        self.with(|imap| {
            if is_again.replace(true) {
                let id = Original::read(mail).unwrap_or_default().id;
                return imap.save_if_missing(folder, flags, mail, &id);
            }
            imap.save(folder, flags, mail)
        })
    }

    /// Returns the folder for drafts, which is created if there is none.
    fn drafts(&mut self) -> Result<String, Trouble> {
        if let Ok(folder) = self.folder_for(Role::Drafts) {
            return Ok(folder);
        }
        self.with(|imap| imap.run(&format!("CREATE {}", quoted(DRAFTS))).map(drop))?;
        self.read_folders()?;
        self.folder_for(Role::Drafts)
    }

    fn keep_draft(&mut self, draft: &Draft, id: &str, old: &[String]) -> Result<(), Unsent> {
        let mail = draft.build(&self.account, id.into())?;
        let folder = self.drafts().map_err(|e| Unsent::Server(said(&e)))?;
        self.put_in(&folder, "\\Seen \\Draft", &mail).map_err(|e| Unsent::Server(said(&e)))?;
        // The new one is there now. If the old ones can't be removed, there is only one too many.
        self.remove_drafts(old, false);
        Ok(())
    }

    /// Removes drafts that the pill has saved before. With `to_trash`, the user can still find them there.
    fn remove_drafts(&mut self, ids: &[String], to_trash: bool) {
        for id in ids.iter().filter(|id| is_own_draft(id)) {
            let gone = self.remove_draft(id, to_trash);
            gone.unwrap_or_else(|e| eprintln!("an old draft isn't removed: {e}"));
        }
    }

    fn remove_draft(&mut self, id: &str, to_trash: bool) -> Result<(), Trouble> {
        let folder = self.drafts()?;
        let gmail = self.is_gmail()?;
        let trash = self.folder_for(Role::Trash);
        self.with(|imap| {
            for uid in imap.with_id(&folder, id)? {
                // Gmail would keep a deleted draft among all mail. A server without UIDPLUS would delete
                // everything that is marked for it, also by another program. Then it goes to the trash.
                match &trash {
                    Ok(trash) if to_trash || gmail || !imap.can("UIDPLUS") => {
                        imap.select(&folder, true)?;
                        imap.run(&format!("UID MOVE {uid} {}", quoted(trash)))?;
                    }
                    _ => erase(imap, &folder, uid)?,
                }
            }
            Ok(())
        })
    }

    fn go_on(&mut self, folder: &str, uid: u32) -> Result<(Box<Draft>, String), Trouble> {
        let raw = self.fetch(folder, uid, false)?;
        let saved = Original::read(&raw).ok_or_else(|| Trouble::Refused(String::new()))?;
        let mut files = Vec::new();
        if !saved.attachments.is_empty() {
            self.opened += 1;
            let there = self.files.save(&self.opened.to_string(), |path| fs::create_dir(path))?;
            for file in &saved.attachments {
                let what = attached(&raw, file.part).unwrap_or_default();
                files.push(put(&there, &file.name, &what)?);
            }
        }
        let id = saved.id.clone();
        Ok((Box::new(Draft::again(saved, files)), id))
    }

    fn send(&mut self, draft: &Draft, drafts: &[String]) -> Result<(), Unsent> {
        let password = self.password.clone().unwrap_or_default();
        let mail = draft.send(&self.account, &password)?;
        // The mail has been sent. If something goes wrong after this, it is only written to the log.
        let kept = self.keep_sent(&mail);
        kept.unwrap_or_else(|e| eprintln!("sent, but it isn't kept among the sent ones: {e}"));
        self.remove_drafts(drafts, false);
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
        part: u32,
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

/// Deletes a mail for good.
fn erase(imap: &mut Imap, folder: &str, uid: u32) -> Result<(), Trouble> {
    imap.select(folder, true)?;
    imap.run(&format!("UID STORE {uid} +FLAGS (\\Deleted)"))?;
    let gone = if imap.can("UIDPLUS") { format!("UID EXPUNGE {uid}") } else { "EXPUNGE".into() };
    imap.run(&gone).map(|_| ())
}

/// Saves a file under a certain name. If the name is taken, it becomes "name (1)". The name comes from the
/// sender, so it is changed if it could lead to another folder or be a hidden file.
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

/// Reads a folder from an answer such as `LIST (\HasNoChildren \Sent) "/" "Sent"`. Returns `None` if it can't
/// be opened.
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

/// Reads the mails with these numbers, in the same order. Also returns everybody who is named in them.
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

/// Waits for new mail as long as the pill runs.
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
        // The order matters. A mail that comes between the two searches is then among the unread, and `top`
        // includes it.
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
        // The number never goes down. Otherwise an older mail would seem new when the last one is moved away.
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
