//! Talks to the mail server on threads of its own, so that the pill doesn't have to wait. One connection does
//! what the user asks for, and another waits for new mail.

use crate::{
    account::{Account, Server, UnlockProblem},
    connection::ConnectionProblem,
    connectivity,
    contacts::{Contacts, WRITTEN_TO_WEIGHT},
    draft::{Draft, DraftProblem, is_saved_by_pill},
    imap::{AnswerPart, CommandPart, Imap, decode_folder_name, part_after, quote_folder_name},
    login::{Login, LoginReason},
    model::{LIST_HEADERS, MailSummary, OpenedMail, OriginalMail, Person, attachment_contents},
};
use gio::glib;
use ostrobar_pill::{TemporaryFolder, Waker};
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
const ANSWER_TIME_LIMIT_SECONDS: u32 = 60;
/// The longest time to wait for news before the mail is checked anyway. Servers don't tell about every
/// change.
const MAX_IDLE_TIME: Duration = Duration::from_secs(20 * 60);
/// How often the server has to show that it is still there during that time.
const KEEP_ALIVE_INTERVAL: Duration = Duration::from_secs(5 * 60);
/// How often to check for new mail on a server that can't tell about it by itself.
const POLL_INTERVAL: Duration = Duration::from_secs(120);
/// After this many failures in a row, the user is told that new mail doesn't come.
const FAILURES_BEFORE_WARNING: u32 = 3;
/// The most new mails that the user is told about when many come at once.
const MAX_NOTIFIED_MAILS: usize = 5;
/// The number of mails that are kept whole in memory, so that they don't have to be fetched again.
const MAX_CACHED_MAILS: usize = 12;
const MAIL_IS_GONE: ConnectionProblem = ConnectionProblem::Explained("the_message_is_gone");
/// The number of mails in each part of a list that is read.
pub const PAGE_SIZE: usize = 60;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FolderRole {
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
    UserFolder,
}

/// The server's names for the special folders.
const SPECIAL_FOLDERS: [(&str, FolderRole); 8] = [
    ("\\Inbox", FolderRole::Inbox),
    ("\\Flagged", FolderRole::Starred),
    ("\\Important", FolderRole::Important),
    ("\\Sent", FolderRole::Sent),
    ("\\Drafts", FolderRole::Drafts),
    ("\\All", FolderRole::All),
    ("\\Junk", FolderRole::Junk),
    ("\\Trash", FolderRole::Trash),
];

pub const INBOX: &str = "INBOX";
/// The usual name of the folder for drafts.
const DRAFTS_FOLDER: &str = "Drafts";

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Folder {
    pub name: String,
    pub label: String,
    pub role: FolderRole,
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
        (Self::Unread, "unread_folder"),
        (Self::Starred, "starred"),
        (Self::Attachments, "with_attachments"),
    ];

    /// Returns what to search for: first in standard IMAP, and then in Gmail's own search language.
    fn search_terms(self) -> (&'static str, &'static str) {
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
pub struct ListQuery {
    pub folder: String,
    pub search_text: String,
    pub filter: Filter,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Page {
    /// The folder that the mails are in. When Gmail searches all mail, this isn't the folder that the user
    /// has open.
    pub folder: String,
    pub total: usize,
    /// The position of the first of these mails in the whole list.
    pub first_index: usize,
    pub mails: Vec<MailSummary>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    Seen,
    Starred,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MoveTarget {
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
    ReadFolders,
    /// Counts the unread mails in the inbox and reads the newest of them.
    ReadUnread,
    /// Reads a part of a list. `request` is a number that comes back with the answer, and `skip` is how many
    /// mails to skip.
    ReadList {
        request: u64,
        list_query: ListQuery,
        skip: usize,
        count: usize,
    },
    OpenMail {
        request: u64,
        folder: String,
        uid: u32,
    },
    /// Reads a mail to answer or forward it.
    ReadOriginal {
        request: u64,
        folder: String,
        uid: u32,
    },
    /// Sends a mail. `saved_ids` has the ids of the drafts of it that are saved on the server, which are then
    /// removed.
    Send {
        request: u64,
        draft: Box<Draft>,
        saved_ids: Vec<String>,
    },
    /// Saves a draft on the server with this id, and then removes the older ones of the same mail.
    SaveDraft {
        draft: Box<Draft>,
        id: String,
        old_ids: Vec<String>,
    },
    /// Moves the drafts with these ids to the trash.
    DiscardDrafts(Vec<String>),
    /// Reads a saved draft, to go on writing it.
    OpenDraft {
        request: u64,
        folder: String,
        uid: u32,
    },
    Mark {
        folder: String,
        uid: u32,
        mark: Mark,
        is_on: bool,
    },
    Move {
        folder: String,
        uid: u32,
        target: MoveTarget,
    },
    /// Deletes a mail that is already in the trash, for good.
    DeleteForGood {
        folder: String,
        uid: u32,
    },
    SaveAttachment {
        folder: String,
        uid: u32,
        part_number: u32,
        name: String,
        should_open: bool,
    },
}

/// The result of a job, or news from the server.
#[derive(Debug)]
pub enum MailEvent {
    Unlocking,
    Connected,
    UnlockFailed(UnlockProblem),
    Folders(Vec<Folder>),
    Unread {
        count: usize,
        newest: Vec<MailSummary>,
    },
    List(u64, Result<Page, ConnectionProblem>),
    MailOpened(u64, Result<Box<OpenedMail>, ConnectionProblem>),
    /// The folder and the number of the mail, and what is needed from it.
    Original(u64, Result<(String, u32, Box<OriginalMail>), ConnectionProblem>),
    Sent(u64, Result<(), DraftProblem>),
    /// A draft has been saved under this id.
    DraftSaved(String, Result<(), DraftProblem>),
    /// A saved draft, and its id.
    DraftOpened(u64, Result<(Box<Draft>, String), ConnectionProblem>),
    Moved(MoveTarget, Result<(), ConnectionProblem>),
    DeletedForGood(Result<(), ConnectionProblem>),
    AttachmentSaved(Result<PathBuf, ConnectionProblem>),
    /// New mail has come.
    NewMail(Vec<MailSummary>),
    /// Something has changed in the inbox.
    InboxChanged,
    /// New mail doesn't come, with the reason, or comes again.
    NewMailDelayed(Option<String>),
    /// The network is back, or the computer has woken up.
    MayConnectAgain,
    Problem(ConnectionProblem),
}

#[derive(Debug, Clone)]
struct EventSender(Sender<MailEvent>, Waker);

impl EventSender {
    fn send(&self, event: MailEvent) {
        // This only fails when the pill is about to end.
        let _ = self.0.send(event);
        self.1.wake();
    }

    /// Tells the pill when it was the last time that the password was sent without the user asking for it.
    fn send_if_given_up(&self, problem: &ConnectionProblem) {
        if let ConnectionProblem::LoginGivenUp(text) = problem {
            self.send(MailEvent::UnlockFailed(UnlockProblem::LoginRefused(text.clone())));
        }
    }
}

/// Connects to the server that has the mail, and logs in with a password.
type Connector = Arc<dyn Fn(&str) -> Result<Imap, ConnectionProblem> + Send + Sync>;

fn connector_to(server: Server) -> Connector {
    Arc::new(move |password| Imap::connect(&server, password, ANSWER_TIME_LIMIT_SECONDS))
}

pub type SharedContacts = Arc<Mutex<Contacts>>;

pub fn lock_contacts(contacts: &SharedContacts) -> MutexGuard<'_, Contacts> {
    contacts.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The pill's connection to the thread that does the jobs.
#[derive(Debug)]
pub struct AccountWorker {
    job_sender: Sender<Job>,
    event_receiver: Receiver<MailEvent>,
}

impl AccountWorker {
    pub fn start(
        account: Account,
        contacts: SharedContacts,
        picture_folder: TemporaryFolder,
        draft_files: TemporaryFolder,
        waker: Waker,
    ) -> Self {
        let ((job_sender, job_receiver), (sender, event_receiver)) = (channel(), channel());
        let event_sender = EventSender(sender, waker);
        let login = Arc::new(Login::default());
        let connectivity_started = connectivity::watch({
            let (login, event_sender) = (login.clone(), event_sender.clone());
            move || {
                login.end_pause();
                event_sender.send(MailEvent::MayConnectAgain);
            }
        });
        // The worker is created in the new thread, because a connection can't be moved between threads.
        thread::spawn(move || {
            let worker = MailWorker {
                connector: connector_to(account.imap.clone()),
                account,
                login,
                is_watching_inbox: false,
                imap: None,
                folders: Vec::new(),
                cached_mails: VecDeque::new(),
                contacts,
                picture_folder,
                draft_files_folder: draft_files,
                last_file_number: 0,
                event_sender,
            };
            // An error means that the network can't be followed, and then there is nothing to wait for.
            let _ = connectivity_started.recv();
            worker.run(&job_receiver);
        });
        Self { job_sender, event_receiver }
    }

    /// Returns a worker that does nothing, for the tests, and the jobs that it gets.
    #[cfg(test)]
    pub fn stand_in() -> (Self, Receiver<Job>) {
        let ((job_sender, jobs), (_, event_receiver)) = (channel(), channel());
        (Self { job_sender, event_receiver }, jobs)
    }

    pub fn send_job(&self, job: Job) {
        if self.job_sender.send(job).is_err() {
            eprintln!("the mail's thread is gone");
        }
    }

    pub fn take_event(&self) -> Option<MailEvent> {
        self.event_receiver.try_recv().ok()
    }
}

struct MailWorker {
    account: Account,
    connector: Connector,
    login: Arc<Login>,
    /// Whether there is a thread that waits for new mail. It starts when a login has worked, and never ends.
    is_watching_inbox: bool,
    imap: Option<Imap>,
    folders: Vec<Folder>,
    /// The mails that were opened last, by folder and number, as the server sent them.
    cached_mails: VecDeque<((String, u32), Vec<u8>)>,
    contacts: SharedContacts,
    /// The files with the open mail's pictures.
    picture_folder: TemporaryFolder,
    /// The attachments of the drafts that the user goes on writing.
    draft_files_folder: TemporaryFolder,
    last_file_number: u64,
    event_sender: EventSender,
}

impl MailWorker {
    fn run(mut self, jobs: &Receiver<Job>) {
        while let Ok(job) = jobs.recv() {
            let affects_unread = matches!(
                job,
                Job::Mark { mark: Mark::Seen, .. }
                    | Job::Move { .. }
                    | Job::DeleteForGood { .. }
                    | Job::OpenMail { .. }
            );
            match self.run_job(job) {
                Ok(Some(event)) => self.event_sender.send(event),
                Ok(None) => {}
                Err(e) => self.event_sender.send(MailEvent::Problem(e)),
            }
            // Without a connection, this would send the password again by itself.
            if affects_unread
                && self.imap.is_some()
                && let Ok(unread_event) = self.read_unread()
            {
                self.event_sender.send(unread_event);
            }
        }
    }

    /// Does a job. Returns `None` if there is nothing to report.
    fn run_job(&mut self, job: Job) -> Result<Option<MailEvent>, ConnectionProblem> {
        Ok(Some(match job {
            Job::Unlock { prompt } => self.unlock_and_connect(prompt),
            Job::ReadFolders => {
                self.read_folders()?;
                MailEvent::Folders(self.folders.clone())
            }
            Job::ReadUnread => self.read_unread()?,
            Job::ReadList { request, list_query, skip, count } => {
                MailEvent::List(request, self.read_list(&list_query, skip, count))
            }
            Job::OpenMail { request, folder, uid } => {
                MailEvent::MailOpened(request, self.open_mail(&folder, uid).map(Box::new))
            }
            Job::ReadOriginal { request, folder, uid } => {
                let original =
                    self.fetch_mail(&folder, uid, false).map(|raw_mail| OriginalMail::read(&raw_mail));
                let original = original.and_then(|original| original.ok_or(MAIL_IS_GONE));
                MailEvent::Original(request, original.map(|original| (folder, uid, Box::new(original))))
            }
            Job::Send { request, draft, saved_ids } => {
                MailEvent::Sent(request, self.send_mail(&draft, &saved_ids))
            }
            Job::SaveDraft { draft, id, old_ids } => {
                let result = self.save_draft(&draft, &id, &old_ids);
                MailEvent::DraftSaved(id, result)
            }
            Job::DiscardDrafts(ids) => {
                self.remove_drafts(&ids, true);
                return Ok(None);
            }
            Job::OpenDraft { request, folder, uid } => {
                MailEvent::DraftOpened(request, self.open_draft(&folder, uid))
            }
            Job::Mark { folder, uid, mark, is_on } => {
                let flag = if mark == Mark::Seen { "\\Seen" } else { "\\Flagged" };
                self.set_flag(&folder, uid, flag, is_on)?;
                return Ok(None);
            }
            Job::Move { folder, uid, target } => {
                MailEvent::Moved(target, self.move_mail(&folder, uid, target))
            }
            Job::DeleteForGood { folder, uid } => {
                MailEvent::DeletedForGood(self.delete_from_trash(&folder, uid))
            }
            Job::SaveAttachment { folder, uid, part_number, name, should_open } => {
                MailEvent::AttachmentSaved(self.save_attachment(
                    &folder,
                    uid,
                    part_number,
                    &name,
                    should_open,
                ))
            }
        }))
    }

    /// Connects, or connects again. `prompt` says that the user has asked for it.
    fn unlock_and_connect(&mut self, prompt: bool) -> MailEvent {
        if self.is_watching_inbox && !self.login.has_problem() {
            // The user may have seen that new mail doesn't come.
            self.login.end_pause();
            return MailEvent::Connected;
        }
        if prompt {
            self.event_sender.send(MailEvent::Unlocking);
        }
        let account = self.account.clone();
        let password = match self.password_to_try(prompt, || account.read_password(prompt)) {
            Ok(password) => password,
            Err(problem) => return MailEvent::UnlockFailed(problem),
        };
        self.imap = None;
        let reason = if prompt { LoginReason::UserAsked } else { LoginReason::ByItself };
        match self.login.log_in_with(&password, reason, |password| (self.connector)(password)) {
            Ok(imap) => self.imap = Some(imap),
            Err(problem) => return MailEvent::UnlockFailed(self.unlock_problem(problem)),
        }
        if self.is_watching_inbox {
            // The other connection tries too, or says again why it can't.
            self.login.end_pause();
        } else {
            self.is_watching_inbox = true;
            let watcher = InboxWatcher {
                connector: self.connector.clone(),
                login: self.login.clone(),
                contacts: self.contacts.clone(),
                event_sender: self.event_sender.clone(),
                last_seen_uid: None,
                failed_tries: 0,
            };
            thread::spawn(move || watcher.run());
        }
        MailEvent::Connected
    }

    /// Returns the password to log in with. One that may be right is used again, so that the pill can go on by itself. If
    /// the user has asked for a new try (`prompt`), it is read again if it can be, because they may have corrected it.
    fn password_to_try(
        &mut self,
        prompt: bool,
        read_password: impl FnOnce() -> Result<String, UnlockProblem>,
    ) -> Result<String, UnlockProblem> {
        match self.login.usable_password() {
            Some(password) if prompt => Ok(read_password().unwrap_or(password)),
            Some(password) => Ok(password),
            None => read_password(),
        }
    }

    /// Returns what a failed connection means for the user.
    fn unlock_problem(&self, problem: ConnectionProblem) -> UnlockProblem {
        match problem {
            ConnectionProblem::LoginGivenUp(text) | ConnectionProblem::LoginRefused(text) => {
                UnlockProblem::LoginRefused(text)
            }
            ConnectionProblem::LoginUndecided(text) | ConnectionProblem::LoginPaused(text) => {
                UnlockProblem::LoginDelayed { problem: text, next_try_at: self.login.next_try_at() }
            }
            // A server that refuses something before the login, such as encryption, may accept it another time.
            ConnectionProblem::Lost(text) | ConnectionProblem::Refused(text) => {
                UnlockProblem::NoConnection(text)
            }
            ConnectionProblem::KEYRING_IS_LOCKED => UnlockProblem::PasswordNotAvailable,
            problem => UnlockProblem::Failed(problem.to_string()),
        }
    }

    /// Does something with the connection. If the connection has been lost, it connects and tries once more.
    fn with_connection<T>(
        &mut self,
        action: impl Fn(&mut Imap) -> Result<T, ConnectionProblem>,
    ) -> Result<T, ConnectionProblem> {
        for is_last_try in [false, true] {
            let imap = match &mut self.imap {
                Some(imap) => imap,
                empty_slot => {
                    let result = self.login.log_in(|password| (self.connector)(password));
                    empty_slot.insert(result.inspect_err(|e| self.event_sender.send_if_given_up(e))?)
                }
            };
            match action(imap) {
                Err(ConnectionProblem::Lost(_)) if !is_last_try => self.imap = None,
                Err(ConnectionProblem::Lost(e)) => {
                    self.imap = None;
                    return Err(ConnectionProblem::Lost(e));
                }
                result => return result,
            }
        }
        Err(ConnectionProblem::Lost("no connection".into()))
    }

    fn read_folders(&mut self) -> Result<(), ConnectionProblem> {
        self.folders = self.with_connection(|imap| {
            let answers = imap.run("LIST \"\" \"*\"")?;
            let mut folders: Vec<_> = answers.iter().filter_map(|answer| parse_folder(answer)).collect();
            // The unread mails aren't counted in the other folders, such as all mail or the trash, because
            // nobody needs that number.
            for folder in &mut folders {
                if matches!(folder.role, FolderRole::Inbox | FolderRole::UserFolder | FolderRole::Drafts) {
                    let status = imap.run(&format!("STATUS {} (UNSEEN)", quote_folder_name(&folder.name)));
                    let status = match status {
                        Err(ConnectionProblem::Refused(_)) => continue,
                        result => result?,
                    };
                    let counts = status.iter().filter_map(|answer| answer.last()).map(AnswerPart::items);
                    let unread_counts =
                        counts.filter_map(|counts| part_after(counts, "UNSEEN")?.text().parse().ok());
                    folder.unread = unread_counts.max().unwrap_or(0);
                }
            }
            // Not all servers say what their folders are for.
            if !folders.iter().any(|folder| folder.role == FolderRole::Drafts)
                && let Some(drafts_folder) =
                    folders.iter_mut().find(|folder| folder.label.eq_ignore_ascii_case(DRAFTS_FOLDER))
            {
                drafts_folder.role = FolderRole::Drafts;
            }
            folders.sort_by_key(|folder| (folder.role as u8, folder.label.to_lowercase()));
            Ok(folders)
        })?;
        Ok(())
    }

    /// Returns the server's folder for something. Not all servers have a folder for everything.
    fn folder_for(&mut self, role: FolderRole) -> Result<Option<String>, ConnectionProblem> {
        if self.folders.is_empty() {
            self.read_folders()?;
        }
        Ok(self.folders.iter().find(|folder| folder.role == role).map(|folder| folder.name.clone()))
    }

    fn read_unread(&mut self) -> Result<MailEvent, ConnectionProblem> {
        self.with_connection(|imap| {
            imap.refresh_folder(INBOX)?;
            let uids = imap.search(&[CommandPart::Plain("UNSEEN")])?;
            let (newest, _) = read_summaries(imap, &uids[..uids.len().min(crate::MAX_PEEK_MAILS)])?;
            Ok(MailEvent::Unread { count: uids.len(), newest })
        })
    }

    fn read_list(
        &mut self,
        list_query: &ListQuery,
        skip: usize,
        count: usize,
    ) -> Result<Page, ConnectionProblem> {
        let search_text = list_query.search_text.trim();
        let searches_gmail = !search_text.is_empty() && self.is_gmail()?;
        // Gmail searches all mail, not only the open folder, unless the user has hidden the folder for all mail.
        let all_mail_folder = if searches_gmail { self.folder_for(FolderRole::All)? } else { None };
        let folder = all_mail_folder.unwrap_or_else(|| list_query.folder.clone());
        let (imap_terms, gmail_terms) = list_query.filter.search_terms();
        let (page, people) = self.with_connection(|imap| {
            imap.refresh_folder(&folder)?;
            let gmail_search = format!("{search_text}{gmail_terms}");
            let uids = match search_text {
                "" => imap.search(&[CommandPart::Plain(imap_terms)])?,
                _ if searches_gmail => imap.search(&[
                    CommandPart::Plain("CHARSET UTF-8 X-GM-RAW "),
                    CommandPart::Literal(gmail_search.as_bytes()),
                ])?,
                _ => {
                    let search_command = format!("CHARSET UTF-8 {imap_terms} TEXT ");
                    imap.search(&[
                        CommandPart::Plain(&search_command),
                        CommandPart::Literal(search_text.as_bytes()),
                    ])?
                }
            };
            let end = uids.len().min(skip + count);
            let (mails, people) = read_summaries(imap, uids.get(skip..end).unwrap_or_default())?;
            Ok((Page { folder: folder.clone(), total: uids.len(), first_index: skip, mails }, people))
        })?;
        let mut contacts = lock_contacts(&self.contacts);
        contacts.add_people(&people, 1);
        contacts.save_if_changed();
        Ok(page)
    }

    /// Returns a mail as it is on the server. With `marks_as_seen`, it is also marked as read.
    fn fetch_mail(
        &mut self,
        folder: &str,
        uid: u32,
        marks_as_seen: bool,
    ) -> Result<Vec<u8>, ConnectionProblem> {
        let cached = self
            .cached_mails
            .iter()
            .find(|((cached_folder, cached_uid), _)| (cached_folder.as_str(), *cached_uid) == (folder, uid));
        if let Some((_, raw_mail)) = cached.filter(|_| !marks_as_seen) {
            return Ok(raw_mail.clone());
        }
        let raw_mail = self.with_connection(|imap| {
            imap.select_folder(folder, marks_as_seen)?;
            let body_item = if marks_as_seen { "BODY[]" } else { "BODY.PEEK[]" };
            let answers = imap.run(&format!("UID FETCH {uid} ({body_item})"))?;
            let body = answers
                .iter()
                .filter_map(|answer| part_after(answer, "FETCH"))
                .find_map(|answer| part_after(answer.items(), "BODY[]"));
            match body {
                Some(AnswerPart::Text(raw_mail)) => Ok(raw_mail.clone()),
                _ => Err(MAIL_IS_GONE),
            }
        })?;
        self.cached_mails.retain(|((cached_folder, cached_uid), _)| {
            (cached_folder.as_str(), *cached_uid) != (folder, uid)
        });
        self.cached_mails.push_back(((folder.into(), uid), raw_mail.clone()));
        if self.cached_mails.len() > MAX_CACHED_MAILS {
            self.cached_mails.pop_front();
        }
        Ok(raw_mail)
    }

    fn open_mail(&mut self, folder: &str, uid: u32) -> Result<OpenedMail, ConnectionProblem> {
        let raw_mail = self.fetch_mail(folder, uid, true)?;
        self.last_file_number += 1;
        self.picture_folder.clear();
        let file_prefix = self.last_file_number.to_string();
        let mail = OpenedMail::read_and_save_pictures(&raw_mail, &self.picture_folder, &file_prefix)
            .ok_or(MAIL_IS_GONE)?;
        let starred = self.with_connection(|imap| {
            let answers = imap.run(&format!("UID FETCH {uid} (FLAGS)"))?;
            let flags =
                answers.iter().filter_map(|answer| part_after(part_after(answer, "FETCH")?.items(), "FLAGS"));
            Ok(flags.flat_map(AnswerPart::items).any(|flag| flag.is_word("\\Flagged")))
        })?;
        Ok(OpenedMail { folder: folder.into(), uid, is_seen: true, is_starred: starred, ..mail })
    }

    fn set_flag(&mut self, folder: &str, uid: u32, flag: &str, is_on: bool) -> Result<(), ConnectionProblem> {
        let sign = if is_on { '+' } else { '-' };
        self.with_connection(|imap| {
            imap.select_folder(folder, true)?;
            imap.run(&format!("UID STORE {uid} {sign}FLAGS ({flag})")).map(|_| ())
        })
    }

    fn move_mail(&mut self, folder: &str, uid: u32, target: MoveTarget) -> Result<(), ConnectionProblem> {
        let destination = match target {
            MoveTarget::Trash => self.trash_folder()?,
            // To archive a mail is to move it out of the inbox. In Gmail it is then in the folder for all
            // mail, and keeps its other labels.
            MoveTarget::Archive => {
                let all_mail_folder = self.folder_for(FolderRole::All)?;
                let archive_folder = all_mail_folder.or_else(|| self.archive_folder());
                archive_folder.ok_or(ConnectionProblem::Explained("no_archive_folder"))?
            }
        };
        self.with_connection(|imap| {
            imap.select_folder(folder, true)?;
            imap.run(&format!("UID MOVE {uid} {}", quote_folder_name(&destination))).map(|_| ())
        })
    }

    /// Deletes a mail that is in the trash. No other mail can be deleted for good.
    fn delete_from_trash(&mut self, folder: &str, uid: u32) -> Result<(), ConnectionProblem> {
        if folder != self.trash_folder()? {
            return Err(ConnectionProblem::Refused("only mail in the trash can be deleted for good".into()));
        }
        // If the server can, only this mail is deleted. Otherwise, so is everything in the folder that is
        // marked for it.
        self.with_connection(|imap| delete_for_good(imap, folder, uid))
    }

    /// Returns the folder for archived mail, on a server that has no folder for all mail.
    fn archive_folder(&self) -> Option<String> {
        let archive = self.folders.iter().find(|folder| folder.name.to_lowercase().ends_with("archive"));
        archive.map(|folder| folder.name.clone())
    }

    fn trash_folder(&mut self) -> Result<String, ConnectionProblem> {
        self.folder_for(FolderRole::Trash)?.ok_or(ConnectionProblem::Explained("no_trash_folder"))
    }

    /// Whether the server is Gmail's. It connects first if there is no connection, because only the server
    /// can tell.
    fn is_gmail(&mut self) -> Result<bool, ConnectionProblem> {
        self.with_connection(|imap| Ok(imap.supports("X-GM-EXT-1")))
    }

    /// Saves a mail that was sent in the folder for sent mails. Gmail does that by itself.
    fn save_sent_mail(&mut self, mail: &[u8]) -> Result<(), ConnectionProblem> {
        if self.is_gmail()? {
            return Ok(());
        }
        let folder = self.folder_for(FolderRole::Sent)?;
        let folder = folder.ok_or_else(|| ConnectionProblem::Refused("no folder for sent mail".into()))?;
        self.save_in_folder(&folder, "\\Seen", mail)
    }

    fn save_in_folder(&mut self, folder: &str, flags: &str, mail: &[u8]) -> Result<(), ConnectionProblem> {
        let is_retry = Cell::new(false);
        self.with_connection(|imap| {
            if is_retry.replace(true) {
                let id = OriginalMail::read(mail).unwrap_or_default().message_id;
                return imap.save_mail_if_missing(folder, flags, mail, &id);
            }
            imap.save_mail(folder, flags, mail)
        })
    }

    /// Returns the folder for drafts, which is created if there is none.
    fn find_or_create_drafts_folder(&mut self) -> Result<String, ConnectionProblem> {
        if let Some(folder) = self.folder_for(FolderRole::Drafts)? {
            return Ok(folder);
        }
        self.with_connection(|imap| {
            imap.run(&format!("CREATE {}", quote_folder_name(DRAFTS_FOLDER))).map(drop)
        })?;
        self.read_folders()?;
        let folder = self.folder_for(FolderRole::Drafts)?;
        folder.ok_or_else(|| ConnectionProblem::Refused("no folder for drafts".into()))
    }

    fn save_draft(&mut self, draft: &Draft, id: &str, old_ids: &[String]) -> Result<(), DraftProblem> {
        let mail = draft.build_mail(&self.account, id.into())?;
        let folder = self.find_or_create_drafts_folder().map_err(DraftProblem::Connection)?;
        self.save_in_folder(&folder, "\\Seen \\Draft", &mail).map_err(DraftProblem::Connection)?;
        // The new one is there now. If the old ones can't be removed, there is only one too many.
        self.remove_drafts(old_ids, false);
        Ok(())
    }

    /// Removes drafts that the pill has saved before. With `to_trash`, the user can still find them there.
    fn remove_drafts(&mut self, ids: &[String], to_trash: bool) {
        for id in ids.iter().filter(|id| is_saved_by_pill(id)) {
            let result = self.remove_draft(id, to_trash);
            result.unwrap_or_else(|e| eprintln!("an old draft isn't removed: {e}"));
        }
    }

    fn remove_draft(&mut self, id: &str, to_trash: bool) -> Result<(), ConnectionProblem> {
        let folder = self.find_or_create_drafts_folder()?;
        let is_gmail = self.is_gmail()?;
        let trash_folder = self.folder_for(FolderRole::Trash)?;
        self.with_connection(|imap| {
            for uid in imap.find_by_id(&folder, id)? {
                // Gmail would keep a deleted draft among all mail. A server without UIDPLUS would delete
                // everything that is marked for it, also by another program. Then it goes to the trash.
                match &trash_folder {
                    Some(trash_folder) if to_trash || is_gmail || !imap.supports("UIDPLUS") => {
                        imap.select_folder(&folder, true)?;
                        imap.run(&format!("UID MOVE {uid} {}", quote_folder_name(trash_folder)))?;
                    }
                    _ => delete_for_good(imap, &folder, uid)?,
                }
            }
            Ok(())
        })
    }

    fn open_draft(&mut self, folder: &str, uid: u32) -> Result<(Box<Draft>, String), ConnectionProblem> {
        let raw_mail = self.fetch_mail(folder, uid, false)?;
        let saved_draft = OriginalMail::read(&raw_mail).ok_or(MAIL_IS_GONE)?;
        let mut files = Vec::new();
        if !saved_draft.attachments.is_empty() {
            self.last_file_number += 1;
            let attachment_folder = self
                .draft_files_folder
                .save(&self.last_file_number.to_string(), |path| fs::create_dir(path))?;
            for attachment in &saved_draft.attachments {
                let contents = attachment_contents(&raw_mail, attachment.part_number).unwrap_or_default();
                files.push(save_file(&attachment_folder, &attachment.name, &contents)?);
            }
        }
        let id = saved_draft.message_id.clone();
        Ok((Box::new(Draft::from_saved(saved_draft, files)), id))
    }

    fn send_mail(&mut self, draft: &Draft, draft_ids: &[String]) -> Result<(), DraftProblem> {
        let password = self.login.password_for_sending().map_err(DraftProblem::Connection)?;
        let mail = draft.send(&self.account, &password)?;
        // The mail has been sent. If something goes wrong after this, it is only written to the log.
        let result = self.save_sent_mail(&mail);
        result.unwrap_or_else(|e| eprintln!("sent, but it isn't kept among the sent ones: {e}"));
        self.remove_drafts(draft_ids, false);
        if let Some((folder, uid)) = &draft.answered_mail {
            let result = self.set_flag(folder, *uid, "\\Answered", true);
            result.unwrap_or_else(|e| eprintln!("sent, but not marked as answered: {e}"));
        }
        let mut contacts = lock_contacts(&self.contacts);
        contacts.add_people(&draft.recipients(), WRITTEN_TO_WEIGHT);
        contacts.save_if_changed();
        Ok(())
    }

    fn save_attachment(
        &mut self,
        folder: &str,
        uid: u32,
        part_number: u32,
        name: &str,
        should_open: bool,
    ) -> Result<PathBuf, ConnectionProblem> {
        let raw_mail = self.fetch_mail(folder, uid, false)?;
        let contents = attachment_contents(&raw_mail, part_number).ok_or(MAIL_IS_GONE)?;
        let default_folder = || glib::home_dir().join("Downloads");
        let download_folder =
            glib::user_special_dir(glib::UserDirectory::Downloads).unwrap_or_else(default_folder);
        let path = save_file(&download_folder, name, &contents)?;
        if should_open {
            ostrobar_pill::launch(&["xdg-open", &path.to_string_lossy()]);
        }
        Ok(path)
    }
}

/// Deletes a mail for good.
fn delete_for_good(imap: &mut Imap, folder: &str, uid: u32) -> Result<(), ConnectionProblem> {
    imap.select_folder(folder, true)?;
    imap.run(&format!("UID STORE {uid} +FLAGS (\\Deleted)"))?;
    let expunge_command =
        if imap.supports("UIDPLUS") { format!("UID EXPUNGE {uid}") } else { "EXPUNGE".into() };
    imap.run(&expunge_command).map(|_| ())
}

/// Saves a file under a certain name. If the name is taken, it becomes "name (1)". The name comes from the
/// sender, so it is changed if it could lead to another folder or be a hidden file.
fn save_file(folder: &Path, name: &str, contents: &[u8]) -> io::Result<PathBuf> {
    fs::create_dir_all(folder)?;
    let name: String = name.chars().map(|c| if c == '/' || c.is_control() { '_' } else { c }).collect();
    let name = name.trim_start_matches('.').trim();
    let name = Path::new(if name.is_empty() { "attachment" } else { name });
    let (stem, extension) = (name.file_stem().unwrap_or_default(), name.extension());
    let extension =
        extension.map(|extension| format!(".{}", extension.to_string_lossy())).unwrap_or_default();
    for copy_number in 0.. {
        let suffix = if copy_number == 0 { String::new() } else { format!(" ({copy_number})") };
        let path = folder.join(format!("{}{suffix}{extension}", stem.to_string_lossy()));
        match fs::File::create_new(&path) {
            Ok(mut file) => return io::Write::write_all(&mut file, contents).map(|()| path),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e),
        }
    }
    Err(io::Error::other("no name is free"))
}

/// Reads a folder from an answer such as `LIST (\HasNoChildren \Sent) "/" "Sent"`. Returns `None` if it can't
/// be opened.
fn parse_folder(answer: &[AnswerPart]) -> Option<Folder> {
    let [kind, flags, separator, name] = answer else { return None };
    if !kind.is_word("LIST")
        || flags.items().iter().any(|flag| flag.is_word("\\Noselect") || flag.is_word("\\NonExistent"))
    {
        return None;
    }
    let name = name.text();
    let special_role = |flag: &AnswerPart| {
        SPECIAL_FOLDERS.iter().find(|(flag_name, _)| flag.is_word(flag_name)).map(|(_, role)| *role)
    };
    let role = if name.eq_ignore_ascii_case(INBOX) {
        FolderRole::Inbox
    } else {
        flags.items().iter().find_map(special_role).unwrap_or_default()
    };
    let label = decode_folder_name(&name);
    let label = label.strip_prefix(&format!("[Gmail]{}", separator.text())).unwrap_or(&label).to_owned();
    Some(Folder { name, label, role, unread: 0 })
}

/// Reads the mails with these numbers, in the same order. Also returns everybody who is named in them.
fn read_summaries(
    imap: &mut Imap,
    uids: &[u32],
) -> Result<(Vec<MailSummary>, Vec<Person>), ConnectionProblem> {
    if uids.is_empty() {
        return Ok((Vec::new(), Vec::new()));
    }
    let uid_list = uids.iter().map(ToString::to_string).collect::<Vec<_>>().join(",");
    let answers =
        imap.run(&format!("UID FETCH {uid_list} (UID FLAGS BODY.PEEK[HEADER.FIELDS ({LIST_HEADERS})])"))?;
    let (mut mails, mut people) = (Vec::new(), Vec::new());
    for parts in answers.iter().filter_map(|answer| part_after(answer, "FETCH")).map(AnswerPart::items) {
        let Some(uid) = part_after(parts, "UID").and_then(|uid| uid.text().parse().ok()) else { continue };
        let flags: Vec<_> = part_after(parts, "FLAGS")
            .map(AnswerPart::items)
            .unwrap_or_default()
            .iter()
            .map(AnswerPart::text)
            .collect();
        let headers_index = parts
            .iter()
            .position(|part| matches!(part, AnswerPart::Word(word) if word.starts_with("BODY[HEADER")));
        let Some(AnswerPart::Text(headers)) = headers_index.and_then(|index| parts.get(index + 1)) else {
            continue;
        };
        let (mail, cc_people) = MailSummary::read_with_cc(uid, &flags, headers);
        people.extend([mail.from.clone()].into_iter().chain(mail.to.clone()).chain(cc_people));
        mails.push(mail);
    }
    people.retain(|person| !person.address.is_empty());
    mails.sort_by_key(|mail| uids.iter().position(|uid| *uid == mail.uid));
    mails.dedup_by_key(|mail| mail.uid);
    Ok((mails, people))
}

/// The connection that waits for new mail.
struct InboxWatcher {
    connector: Connector,
    login: Arc<Login>,
    contacts: SharedContacts,
    event_sender: EventSender,
    last_seen_uid: Option<u32>,
    /// How many times in a row it hasn't come so far that it could read the inbox.
    failed_tries: u32,
}

impl InboxWatcher {
    /// Waits for new mail as long as the pill runs.
    fn run(mut self) {
        loop {
            let interruptions = self.login.interruption_count();
            let result = self
                .login
                .log_in(|password| (self.connector)(password))
                .and_then(|imap| self.watch_until_lost(imap));
            let Err(problem) = result else { continue };
            eprintln!("the connection that waits for new mail: {problem}");
            self.failed_tries += 1;
            self.event_sender.send_if_given_up(&problem);
            if self.failed_tries >= FAILURES_BEFORE_WARNING {
                self.event_sender.send(MailEvent::NewMailDelayed(Some(problem.to_string())));
            }
            self.login.wait_for_next_try(interruptions);
        }
    }

    fn watch_until_lost(&mut self, mut imap: Imap) -> Result<(), ConnectionProblem> {
        imap.select_folder(INBOX, false)?;
        loop {
            imap.has_new_mail = false;
            // The order matters. A mail that comes between the two searches is then among the unread, and `newest_uid`
            // includes it.
            let uids = imap.search(&[CommandPart::Plain("ALL")])?;
            let unread_uids = imap.search(&[CommandPart::Plain("UNSEEN")])?;
            let newest_uid = uids.first().max(unread_uids.first()).copied().unwrap_or(0);
            if let Some(last_seen_uid) =
                self.last_seen_uid.filter(|last_seen_uid| newest_uid > *last_seen_uid)
            {
                let new_uids: Vec<_> = unread_uids
                    .into_iter()
                    .filter(|uid| *uid > last_seen_uid)
                    .take(MAX_NOTIFIED_MAILS)
                    .collect();
                let (mails, people) = read_summaries(&mut imap, &new_uids)?;
                lock_contacts(&self.contacts).add_people(&people, 1);
                if !mails.is_empty() {
                    self.event_sender.send(MailEvent::NewMail(mails));
                }
            }
            // The number never goes down. Otherwise an older mail would seem new when the last one is moved away.
            self.last_seen_uid = Some(self.last_seen_uid.unwrap_or(0).max(newest_uid));
            if std::mem::take(&mut self.failed_tries) >= FAILURES_BEFORE_WARNING {
                self.event_sender.send(MailEvent::NewMailDelayed(None));
            }
            self.event_sender.send(MailEvent::InboxChanged);
            if imap.supports("IDLE") {
                imap.wait_for_change(MAX_IDLE_TIME, KEEP_ALIVE_INTERVAL)?;
            } else {
                thread::sleep(POLL_INTERVAL);
                imap.run("NOOP")?;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_server;
    use std::{
        net::{Shutdown, TcpStream},
        time::Instant,
    };

    #[test]
    fn folders_and_what_they_are_for() {
        let text_part = |text: &str| AnswerPart::Text(text.into());
        let word_part = |word: &str| AnswerPart::Word(word.into());
        let parse = |flags: &[&str], name: &str| {
            parse_folder(&[
                word_part("LIST"),
                AnswerPart::List(flags.iter().map(|flag| word_part(flag)).collect()),
                text_part("/"),
                text_part(name),
            ])
        };
        let sent_folder = parse(&["\\HasNoChildren", "\\Sent"], "[Gmail]/Skickat").expect("a folder");
        assert_eq!(
            (sent_folder.label.as_str(), sent_folder.role, sent_folder.name.as_str()),
            ("Skickat", FolderRole::Sent, "[Gmail]/Skickat")
        );
        assert_eq!(parse(&[], "inbox").map(|folder| folder.role), Some(FolderRole::Inbox));
        assert_eq!(parse(&[], "Bills/2026").map(|folder| folder.role), Some(FolderRole::UserFolder));
        assert!(parse(&["\\Noselect"], "[Gmail]").is_none());
    }

    const TEST_TIME_LIMIT: Duration = Duration::from_secs(30);

    /// A stand-in for the mail server. It counts how often the password is sent, and answers as it is told.
    #[derive(Default)]
    struct FakeServer {
        sent_passwords: Mutex<Vec<String>>,
        answer: Mutex<Option<ConnectionProblem>>,
        after_login: Mutex<AfterLogin>,
    }

    /// What the server does after a login that works.
    #[derive(Default)]
    enum AfterLogin {
        #[default]
        IsSilent,
        HangsUp,
        /// It has room for one connection, and a new login throws out the last one. Holds the server's end of it.
        ThrowsOutTheLast(Option<TcpStream>),
    }

    impl FakeServer {
        fn refused() -> ConnectionProblem {
            ConnectionProblem::LoginRefused("wrong password".into())
        }

        fn hung_up() -> ConnectionProblem {
            ConnectionProblem::LoginUndecided("the server closed the connection".into())
        }

        /// Sets how it answers from now on. None is a login that works.
        fn set_answer(&self, answer: Option<ConnectionProblem>) {
            *self.answer.lock().unwrap() = answer;
        }

        fn log_in(&self, password: &str) -> Result<Imap, ConnectionProblem> {
            let answer = self.answer.lock().unwrap().clone();
            if !matches!(answer, Some(ConnectionProblem::Lost(_))) {
                self.sent_passwords.lock().unwrap().push(password.into());
            }
            if let Some(problem) = answer {
                return Err(problem);
            }
            let hang_up = |stream: &TcpStream| stream.shutdown(Shutdown::Both).unwrap_or_default();
            let connection = match &mut *self.after_login.lock().unwrap() {
                AfterLogin::IsSilent => test_server::start(&[]).0,
                AfterLogin::HangsUp => {
                    let (connection, stream) = test_server::start_accepting();
                    hang_up(&stream);
                    connection
                }
                AfterLogin::ThrowsOutTheLast(last_stream) => {
                    let (connection, stream) = test_server::start_accepting();
                    last_stream.replace(stream).iter().for_each(hang_up);
                    connection
                }
            };
            Ok(Imap::on_connection(connection).with_idle())
        }

        fn sent_count(&self) -> usize {
            self.sent_passwords.lock().unwrap().len()
        }
    }

    /// Returns a worker for a [`FakeServer`], and its events. The pauses are 5 ms where they are 30 s, so the longest
    /// is 0.6 s.
    fn worker_and_server() -> (MailWorker, Arc<FakeServer>, Receiver<MailEvent>) {
        let (mut worker, server) = (test_worker(made_up_account()), Arc::new(FakeServer::default()));
        let (sender, events) = channel();
        worker.event_sender.0 = sender;
        worker.login = Arc::new(Login::with_reconnect_delay(Duration::from_millis(5)));
        worker.connector = Arc::new({
            let server = server.clone();
            move |password| server.log_in(password)
        });
        (worker, server, events)
    }

    /// Logs in with a password as if the keyring had it, without starting to wait for new mail.
    fn log_in(worker: &MailWorker, password: &str) {
        let result = worker
            .login
            .log_in_with(password, LoginReason::ByItself, |password| (worker.connector)(password));
        result.expect("logged in");
    }

    fn start_watcher(worker: &mut MailWorker) {
        worker.is_watching_inbox = true;
        let watcher = InboxWatcher {
            connector: worker.connector.clone(),
            login: worker.login.clone(),
            contacts: worker.contacts.clone(),
            event_sender: worker.event_sender.clone(),
            last_seen_uid: None,
            failed_tries: 0,
        };
        thread::spawn(move || watcher.run());
    }

    fn is_given_up(event: &MailEvent) -> bool {
        matches!(event, MailEvent::UnlockFailed(UnlockProblem::LoginRefused(_)))
    }

    #[test]
    fn a_refused_password_is_sent_eight_times_in_all() {
        let (mut worker, server, events) = worker_and_server();
        log_in(&worker, "made up");
        server.set_answer(Some(FakeServer::refused()));
        start_watcher(&mut worker);
        // The user clicks all the time.
        let mut given_up_count = 0;
        let started_at = Instant::now();
        while given_up_count == 0 {
            assert!(started_at.elapsed() < TEST_TIME_LIMIT, "it goes on for ever");
            worker.read_folders().expect_err("refused");
            given_up_count += events.try_iter().filter(is_given_up).count();
            thread::sleep(Duration::from_millis(1));
        }
        assert_eq!(
            server.sent_count(),
            1 + 8,
            "after the login that worked, the watcher and the clicks send 8"
        );

        // Nothing makes it send the password again by itself.
        worker.login.end_pause();
        thread::sleep(Duration::from_millis(100));
        worker.read_folders().expect_err("refused");
        worker.login.password_for_sending().expect_err("no mail is sent either");
        assert_eq!(server.sent_count(), 1 + 8);
        assert_eq!(events.try_iter().filter(is_given_up).count(), 0, "it is told once");

        // The user asks for a new try, once with the same password and once with the right one.
        let unlock = |password: &str| {
            let result = worker
                .login
                .log_in_with(password, LoginReason::UserAsked, |password| (worker.connector)(password));
            result.is_ok()
        };
        assert!(!unlock("made up"));
        thread::sleep(Duration::from_millis(100));
        assert_eq!(server.sent_count(), 1 + 8 + 1);
        server.set_answer(None);
        assert!(unlock("corrected"));
        while server.sent_count() < 1 + 8 + 3 {
            assert!(started_at.elapsed() < TEST_TIME_LIMIT, "the watcher has stopped");
            thread::sleep(Duration::from_millis(1));
        }
        assert_eq!(
            server.sent_passwords.lock().unwrap()[10..12],
            ["corrected", "corrected"],
            "the watcher goes on"
        );
    }

    #[test]
    fn a_server_that_hangs_up_is_tried_for_ever_but_seldom() {
        let (mut worker, server, events) = worker_and_server();
        log_in(&worker, "made up");
        server.set_answer(Some(FakeServer::hung_up()));
        start_watcher(&mut worker);
        // The pauses are 10, 20, 40, 80, 160, 320, 600 ms and then 600 ms again.
        let started_at = Instant::now();
        while server.sent_count() < 1 + 9 {
            assert!(started_at.elapsed() < TEST_TIME_LIMIT, "it has stopped");
            worker.read_folders().expect_err("no login");
            thread::sleep(Duration::from_millis(1));
        }
        let events: Vec<_> = events.try_iter().collect();
        assert!(!events.iter().any(is_given_up), "it never gives up");
        assert!(matches!(events.first(), Some(MailEvent::NewMailDelayed(Some(_)))), "{events:?}");

        // A pause ends when something has changed, and then new mail comes again.
        server.set_answer(None);
        let sent_count = server.sent_count();
        thread::sleep(Duration::from_millis(20));
        worker.login.end_pause();
        thread::sleep(Duration::from_millis(100));
        assert!(server.sent_count() > sent_count, "it doesn't wait for 600 ms");
    }

    /// Returns how many logins there are in a second, and at most how many there may be if each connection waits before
    /// it logs in again. The wait is 50 ms where it is 30 s.
    fn logins_in_a_second(after_login: AfterLogin, connection_count: usize) -> (usize, usize) {
        let (mut worker, server, events) = worker_and_server();
        let reconnect_delay = Duration::from_millis(50);
        worker.login = Arc::new(Login::with_reconnect_delay(reconnect_delay));
        *server.after_login.lock().unwrap() = after_login;
        log_in(&worker, "made up");
        start_watcher(&mut worker);
        let started_at = Instant::now();
        while started_at.elapsed() < Duration::from_secs(1) {
            // The pill counts the unread mails each time the inbox has changed.
            if let Ok(MailEvent::InboxChanged) = events.recv_timeout(Duration::from_millis(5)) {
                _ = worker.read_unread();
            }
        }
        let waits = started_at.elapsed().as_millis() / reconnect_delay.as_millis();
        (server.sent_count(), 1 + connection_count * (1 + usize::try_from(waits).unwrap()))
    }

    #[test]
    fn a_server_that_hangs_up_after_the_login_isnt_flooded() {
        let (login_count, max_count) = logins_in_a_second(AfterLogin::HangsUp, 1);
        assert!((3..=max_count).contains(&login_count), "{login_count} logins, and not {max_count}");
    }

    #[test]
    fn two_connections_dont_throw_each_other_out_all_the_time() {
        let (login_count, max_count) = logins_in_a_second(AfterLogin::ThrowsOutTheLast(None), 2);
        assert!((3..=max_count).contains(&login_count), "{login_count} logins, and not {max_count}");
    }

    #[test]
    fn the_first_login_goes_on_if_the_server_hangs_up_and_not_if_it_refuses() {
        let (worker, server, _events) = worker_and_server();
        let unlock_by_itself = |answer| {
            server.set_answer(answer);
            let result = worker
                .login
                .log_in_with("made up", LoginReason::ByItself, |password| (worker.connector)(password));
            result.map(drop).map_err(|problem| worker.unlock_problem(problem))
        };
        let result = unlock_by_itself(Some(FakeServer::hung_up()));
        assert!(matches!(result, Err(UnlockProblem::LoginDelayed { .. })), "{result:?}");
        let result = unlock_by_itself(Some(FakeServer::hung_up()));
        assert!(matches!(result, Err(UnlockProblem::LoginDelayed { .. })), "{result:?}");
        assert_eq!(server.sent_count(), 1, "the second try comes too soon");
        thread::sleep(Duration::from_millis(15));
        for _ in 0..3 {
            let result = unlock_by_itself(Some(FakeServer::refused()));
            assert!(matches!(result, Err(UnlockProblem::LoginRefused(_))), "{result:?}");
            thread::sleep(Duration::from_millis(30));
        }
        assert_eq!(server.sent_count(), 2, "a refused password isn't sent again");
    }

    #[test]
    fn a_server_that_refuses_encryption_is_tried_again() {
        let (mut worker, server, _events) = worker_and_server();
        let lost = |_: &str| Err::<(), _>(ConnectionProblem::Lost("no route".into()));
        worker.login.log_in_with("made up", LoginReason::ByItself, lost).expect_err("no route");
        server.set_answer(Some(ConnectionProblem::Refused("no TLS now".into())));
        let event = worker.unlock_and_connect(false);
        let is_tried_again = matches!(&event, MailEvent::UnlockFailed(UnlockProblem::NoConnection(text)) if text == "no TLS now");
        assert!(is_tried_again, "{event:?}");
    }

    #[test]
    fn the_password_is_read_again_when_the_user_asks_for_a_new_try() {
        let (mut worker, _server, _events) = worker_and_server();
        assert!(matches!(
            worker.unlock_problem(ConnectionProblem::KEYRING_IS_LOCKED),
            UnlockProblem::PasswordNotAvailable
        ));
        assert!(worker.password_to_try(false, || Err(UnlockProblem::PasswordNotAvailable)).is_err());
        log_in(&worker, "old");
        for (prompt, expected_password) in [(false, "old"), (true, "corrected")] {
            let password = worker.password_to_try(prompt, || Ok("corrected".into())).expect("a password");
            assert_eq!(password, expected_password);
        }
        let password = worker.password_to_try(true, || Err(UnlockProblem::PasswordNotAvailable));
        assert_eq!(password.expect("the one that is known"), "old");
    }

    #[test]
    fn a_password_isnt_asked_for_again_when_the_server_cant_be_reached() {
        let mut worker = test_worker(made_up_account());
        let lost = |_: &str| Err::<(), _>(ConnectionProblem::Lost("no route".into()));
        worker.login.log_in_with("made up", LoginReason::UserAsked, lost).expect_err("no route");
        for _ in 0..2 {
            let event = worker.unlock_and_connect(false);
            assert!(matches!(event, MailEvent::UnlockFailed(UnlockProblem::NoConnection(_))), "{event:?}");
        }
        assert_eq!(worker.login.usable_password().as_deref(), Some("made up"));
    }

    /// Returns an account on a server that can't be reached.
    fn made_up_account() -> Account {
        let server = || Server {
            host: "127.0.0.1".into(),
            port: closed_port(),
            user: "me".into(),
            starts_with_tls: false,
        };
        Account::made_up_account("me@example.org", server(), server())
    }

    fn test_worker(account: Account) -> MailWorker {
        let (sender, _) = channel();
        MailWorker {
            connector: connector_to(account.imap.clone()),
            account,
            login: Arc::default(),
            is_watching_inbox: false,
            imap: None,
            folders: Vec::new(),
            cached_mails: VecDeque::new(),
            contacts: SharedContacts::default(),
            picture_folder: TemporaryFolder::new("mail-test"),
            draft_files_folder: TemporaryFolder::new("mail-test-drafts"),
            last_file_number: 0,
            event_sender: EventSender(sender, ostrobar_pill::Bar::stand_in().waker().expect("a waker")),
        }
    }

    #[test]
    fn a_server_without_a_trash_can_archive() {
        let server = || Server { host: String::new(), port: 0, user: String::new(), starts_with_tls: true };
        let mut worker = test_worker(Account::made_up_account("me@example.org", server(), server()));
        let folder = |name: &str, role| Folder { name: name.into(), label: name.into(), role, unread: 0 };
        worker.folders = vec![folder(INBOX, FolderRole::Inbox), folder("Archive", FolderRole::UserFolder)];
        let (connection, server_thread) = test_server::start(&["a1 OK\r\n", "a2 OK\r\n"]);
        worker.imap = Some(Imap::on_connection(connection));
        worker.move_mail(INBOX, 7, MoveTarget::Archive).expect("archived");
        let result = worker.move_mail(INBOX, 7, MoveTarget::Trash);
        assert!(matches!(result, Err(ConnectionProblem::Explained("no_trash_folder"))), "{result:?}");
        worker.folders.truncate(1);
        let result = worker.move_mail(INBOX, 7, MoveTarget::Archive);
        assert!(matches!(result, Err(ConnectionProblem::Explained("no_archive_folder"))), "{result:?}");
        drop(worker);
        assert_eq!(
            server_thread.join().expect("heard"),
            ["a1 SELECT \"INBOX\"", "a2 UID MOVE 7 \"Archive\""]
        );
    }

    /// Returns a port that nothing listens on.
    fn closed_port() -> u16 {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("a port");
        listener.local_addr().expect("its number").port()
    }

    #[test]
    fn a_file_never_goes_over_another_or_elsewhere() {
        let folder = std::env::temp_dir().join(format!("ostrobar-mail-{}", std::process::id()));
        let save_as = |name: &str| {
            save_file(&folder, name, b"x").map(|path| path.strip_prefix(&folder).map(Path::to_path_buf))
        };
        let results: Vec<_> = ["a.pdf", "a.pdf", "../../.b", "/etc/c", ".."]
            .iter()
            .map(|file_name| save_as(file_name))
            .collect();
        let names: Vec<_> = results
            .into_iter()
            .map(|result| result.expect("written").expect("inside").display().to_string())
            .collect();
        assert_eq!(names, ["a.pdf", "a (1).pdf", "_.._.b", "_etc_c", "attachment"]);
        fs::remove_dir_all(folder).expect("removed");
    }
}
