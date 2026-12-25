//! Talks to the mail server on threads of its own, so that the pill doesn't have to wait. One connection does
//! what the user asks for, and another waits for new mail.

use crate::{
    account::{Account, UnlockProblem},
    connection::ConnectionProblem,
    contacts::{Contacts, WRITTEN_TO_WEIGHT},
    draft::{Draft, DraftProblem, is_saved_by_pill},
    imap::{AnswerPart, CommandPart, Imap, decode_folder_name, part_after, quote_folder_name},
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
/// How long to wait before connecting again after the connection was lost.
const RECONNECT_DELAY: Duration = Duration::from_secs(30);
/// The longest wait before logging in again when the server hasn't accepted the password. Many servers lock an account
/// after too many wrong passwords.
const MAX_LOGIN_DELAY: Duration = Duration::from_secs(60 * 60);
/// How many times in a row the pill sends a password by itself that the server doesn't accept. It takes about two hours.
const MAX_FAILED_LOGINS: u32 = 8;
/// The most new mails that the user is told about when many come at once.
const MAX_NOTIFIED_MAILS: usize = 5;
/// The number of mails that are kept whole in memory, so that they don't have to be fetched again.
const MAX_CACHED_MAILS: usize = 12;
const MAIL_IS_GONE: ConnectionProblem = ConnectionProblem::Explained("the_message_is_gone");
const KEYRING_IS_LOCKED: ConnectionProblem = ConnectionProblem::Explained("waiting_for_the_keyring");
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
        // The worker is created in the new thread, because a connection can't be moved between threads.
        thread::spawn(move || {
            let worker = MailWorker {
                account,
                password: None,
                untried_password: None,
                inbox_watcher: None,
                imap: None,
                folders: Vec::new(),
                cached_mails: VecDeque::new(),
                contacts,
                picture_folder,
                draft_files_folder: draft_files,
                last_file_number: 0,
                event_sender,
            };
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
    password: Option<String>,
    /// The password from a try to connect when the server couldn't be reached. The user shouldn't have to give it again.
    untried_password: Option<String>,
    /// The thread that waits for new mail.
    inbox_watcher: Option<thread::JoinHandle<()>>,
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
            Job::Unlock { prompt } => return Ok(self.unlock_and_connect(prompt)),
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

    fn unlock_and_connect(&mut self, prompt: bool) -> Option<MailEvent> {
        // The thread ends when the server no longer accepts the password. Then a password is needed again.
        if self.inbox_watcher.as_ref().is_some_and(|watcher| !watcher.is_finished()) {
            return None;
        }
        (self.imap, self.password) = (None, None);
        if prompt {
            self.event_sender.send(MailEvent::Unlocking);
        }
        let account = self.account.clone();
        let password = match self.password_to_try(prompt, || account.read_password(prompt)) {
            Ok(password) => password,
            Err(problem) => return Some(MailEvent::UnlockFailed(problem)),
        };
        let imap = match Imap::connect(&self.account.imap, &password, ANSWER_TIME_LIMIT_SECONDS) {
            Ok(imap) => imap,
            Err(problem) => {
                return Some(MailEvent::UnlockFailed(self.handle_connection_problem(password, problem)));
            }
        };
        (self.imap, self.password) = (Some(imap), Some(password.clone()));
        let (account, contacts, event_sender) =
            (self.account.clone(), self.contacts.clone(), self.event_sender.clone());
        self.inbox_watcher =
            Some(thread::spawn(move || watch_inbox(&account, &password, &contacts, &event_sender)));
        Some(MailEvent::Connected)
    }

    /// Returns the password to log in with. One that hasn't been sent yet is used again, so that the pill can go on by
    /// itself. If the user has asked for a new try (`prompt`), it is always read again, because they may have corrected
    /// it.
    fn password_to_try(
        &mut self,
        prompt: bool,
        read_password: impl FnOnce() -> Result<String, UnlockProblem>,
    ) -> Result<String, UnlockProblem> {
        self.untried_password.take().filter(|_| !prompt).map_or_else(read_password, Ok)
    }

    /// Returns what a failed connection means for the user. The password is only kept if it hasn't been sent. If it has,
    /// the user has to ask for a new try.
    fn handle_connection_problem(&mut self, password: String, problem: ConnectionProblem) -> UnlockProblem {
        match problem {
            ConnectionProblem::Lost(text) => {
                self.untried_password = Some(password);
                UnlockProblem::NoConnection(text)
            }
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
                    let password = self.password.as_deref();
                    let password = password.ok_or(KEYRING_IS_LOCKED)?;
                    empty_slot.insert(Imap::connect(&self.account.imap, password, ANSWER_TIME_LIMIT_SECONDS)?)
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
        let password = self.password.clone().ok_or(DraftProblem::Connection(KEYRING_IS_LOCKED))?;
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

/// Counts the times in a row that the server hasn't accepted the password.
#[derive(Debug, Default)]
struct LoginTries {
    failed_logins: u32,
}

impl LoginTries {
    /// The server has accepted the password.
    fn note_success(&mut self) {
        self.failed_logins = 0;
    }

    /// Returns how long to wait before trying again. Returns `None` if the password mustn't be sent again until the user
    /// has done something about it.
    fn delay_after(&mut self, problem: &ConnectionProblem) -> Option<Duration> {
        if !problem.is_failed_login() {
            return Some(RECONNECT_DELAY);
        }
        self.failed_logins += 1;
        (self.failed_logins < MAX_FAILED_LOGINS)
            .then(|| (RECONNECT_DELAY * (1 << self.failed_logins)).min(MAX_LOGIN_DELAY))
    }
}

/// Waits for new mail as long as the pill runs and the server accepts the password.
fn watch_inbox(account: &Account, password: &str, contacts: &SharedContacts, event_sender: &EventSender) {
    let (mut last_seen_uid, mut login_tries) = (None, LoginTries::default());
    loop {
        let connection = Imap::connect(&account.imap, password, ANSWER_TIME_LIMIT_SECONDS);
        if connection.is_ok() {
            login_tries.note_success();
        }
        let result =
            connection.and_then(|imap| watch_until_lost(imap, contacts, event_sender, &mut last_seen_uid));
        let Err(problem) = result else { continue };
        eprintln!("the connection that waits for new mail: {problem}");
        let Some(delay) = login_tries.delay_after(&problem) else {
            event_sender.send(MailEvent::UnlockFailed(UnlockProblem::Failed(problem.to_string())));
            return;
        };
        thread::sleep(delay);
    }
}

fn watch_until_lost(
    mut imap: Imap,
    contacts: &SharedContacts,
    event_sender: &EventSender,
    last_seen_uid: &mut Option<u32>,
) -> Result<(), ConnectionProblem> {
    imap.select_folder(INBOX, false)?;
    loop {
        imap.has_new_mail = false;
        // The order matters. A mail that comes between the two searches is then among the unread, and `newest_uid`
        // includes it.
        let uids = imap.search(&[CommandPart::Plain("ALL")])?;
        let unread_uids = imap.search(&[CommandPart::Plain("UNSEEN")])?;
        let newest_uid = uids.first().max(unread_uids.first()).copied().unwrap_or(0);
        if let Some(last_seen_uid) = last_seen_uid.filter(|last_seen_uid| newest_uid > *last_seen_uid) {
            let new_uids: Vec<_> =
                unread_uids.into_iter().filter(|uid| *uid > last_seen_uid).take(MAX_NOTIFIED_MAILS).collect();
            let (mails, people) = read_summaries(&mut imap, &new_uids)?;
            lock_contacts(contacts).add_people(&people, 1);
            if !mails.is_empty() {
                event_sender.send(MailEvent::NewMail(mails));
            }
        }
        // The number never goes down. Otherwise an older mail would seem new when the last one is moved away.
        *last_seen_uid = Some(last_seen_uid.unwrap_or(0).max(newest_uid));
        event_sender.send(MailEvent::InboxChanged);
        if imap.supports("IDLE") {
            imap.wait_for_change(MAX_IDLE_TIME, KEEP_ALIVE_INTERVAL)?;
        } else {
            thread::sleep(POLL_INTERVAL);
            imap.run("NOOP")?;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{account::Server, test_server};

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

    #[test]
    fn a_password_that_isnt_accepted_is_sent_more_and_more_seldom_and_not_forever() {
        let refused = ConnectionProblem::LoginRefused("wrong password".into());
        let lost_at_login = ConnectionProblem::LoginLost("the server closed the connection".into());
        let lost = ConnectionProblem::Lost("no route".into());
        for problem in [&refused, &lost_at_login] {
            let mut login_tries = LoginTries::default();
            let delays_minutes: Vec<_> = std::iter::from_fn(|| login_tries.delay_after(problem))
                .map(|delay| delay.as_secs() / 60)
                .collect();
            assert_eq!(delays_minutes, [1, 2, 4, 8, 16, 32, 60], "{problem:?}");
        }
        let mut login_tries = LoginTries::default();
        login_tries.delay_after(&refused);
        login_tries.delay_after(&refused);
        assert_eq!(login_tries.delay_after(&lost), Some(RECONNECT_DELAY), "no password was sent");
        assert_eq!(login_tries.delay_after(&refused), Some(RECONNECT_DELAY * 8), "the count goes on");
    }

    #[test]
    fn a_login_that_works_ends_the_long_pauses() {
        let refused_login = ConnectionProblem::LoginRefused("too busy".into());
        let mut login_tries = LoginTries::default();
        login_tries.delay_after(&refused_login);
        login_tries.delay_after(&refused_login);
        login_tries.note_success();
        for _ in 0..20 {
            let refused_idle = ConnectionProblem::Refused("no IDLE now".into());
            assert_eq!(login_tries.delay_after(&refused_idle), Some(RECONNECT_DELAY), "only a login counts");
        }
        assert_eq!(login_tries.delay_after(&refused_login), Some(RECONNECT_DELAY * 2));
    }

    #[test]
    fn a_password_that_has_been_sent_isnt_kept_for_another_try() {
        let mut worker = test_worker(made_up_account());
        let problem =
            worker.handle_connection_problem("made up".into(), ConnectionProblem::LoginLost("gone".into()));
        assert!(matches!(problem, UnlockProblem::Failed(_)), "{problem:?}");
        assert_eq!(worker.untried_password, None);
        worker.handle_connection_problem("made up".into(), ConnectionProblem::Lost("no route".into()));
        assert_eq!(worker.untried_password.as_deref(), Some("made up"));
    }

    #[test]
    fn the_password_is_read_again_when_the_user_asks_for_a_new_try() {
        let mut worker = test_worker(made_up_account());
        for (prompt, expected_password) in [(false, "old"), (true, "corrected")] {
            worker.untried_password = Some("old".into());
            let password = worker.password_to_try(prompt, || Ok("corrected".into())).expect("a password");
            assert_eq!(password, expected_password);
        }
    }

    #[test]
    fn a_password_isnt_asked_for_again_when_the_server_cant_be_reached() {
        let mut worker = test_worker(made_up_account());
        worker.untried_password = Some("made up".into());
        for _ in 0..2 {
            let event = worker.unlock_and_connect(false);
            assert!(
                matches!(event, Some(MailEvent::UnlockFailed(UnlockProblem::NoConnection(_)))),
                "{event:?}"
            );
        }
        assert_eq!(worker.untried_password.as_deref(), Some("made up"));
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
            account,
            password: None,
            untried_password: None,
            inbox_watcher: None,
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
