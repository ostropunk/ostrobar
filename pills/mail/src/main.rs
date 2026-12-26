//! The mail pill: the number of unread mails on the bar, and a whole mail program for one account.

mod account;
mod account_worker;
mod connection;
mod connectivity;
mod contacts;
mod draft;
mod html;
mod imap;
mod login;
mod model;
mod other_programs;
#[cfg(test)]
mod test_server;
mod view;

use account::{Account, UnlockProblem};
use account_worker::{
    AccountWorker, Filter, FolderRole, INBOX, Job, ListQuery, MailEvent, Mark, MoveTarget, PAGE_SIZE,
    SharedContacts, lock_contacts,
};
use connection::ConnectionProblem;
use contacts::Contacts;
use draft::{Draft, DraftKind, DraftProblem};
use login::uptime_ms;
use model::{MailPicture, MailSummary, OpenedMail, OriginalMail};
use ostrobar_bus::{
    files,
    notifications::{self, Notification, UserResponse},
};
use ostrobar_pill::{
    Bar, DateTimeFormat, NextEvent, Settings, TemporaryFolder, Texts, Waker, Work, file, load_texts,
    notification, now, retry_pause_ms, text_setting, web,
};
use ostrobar_protocol::{
    message::{ElementValue, FromPill, ParcelState, Place, Receiver, Surroundings, ToPill},
    view::{Part, View},
};
use serde_json::Value as Json;
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    io,
    path::PathBuf,
    sync::{Arc, Mutex},
};
use view::{AccountState, CardState, DISCARD, DeleteQuestion, DraftEditor, SAVE, ViewData, is_trash};

/// What the user runs to log in again when the pill isn't on the bar.
const UNLOCK_COMMAND: &str = "ostrobar mail unlock";
const COMMANDS: [&str; 4] = ["toggle", "compose", "fullscreen", "unlock"];
const OWN_NOTIFICATION_RECEIVER: &str = "mail.ownNotifications";
const COMPOSE_RECEIVER: &str = "mail.compose";
/// The question that other pills ask about a notification.
const OWN_NOTIFICATION_QUESTION: &str = "is-own-notification";
/// The name that our own notifications have as their desktop entry.
const DESKTOP_ENTRY: &str = "ostrobar-mail";
/// The most unread mails that are shown in the peek, with the newest first.
const MAX_PEEK_MAILS: usize = 8;
/// How often the pill checks whether the keyring has been unlocked, in milliseconds. The user isn't asked
/// anything.
const UNLOCK_CHECK_INTERVAL_MS: i64 = 20_000;
/// The longest wait before the pill tries again to reach a server that it couldn't reach at first, in milliseconds.
const MAX_CONNECTION_PAUSE_MS: i64 = 5 * 60_000;
/// Only this many of a mail's first pictures are checked for ones to fetch from the web.
const MAX_WEB_PICTURES: usize = 40;

/// A result from something other than the mail server.
enum WorkResult {
    /// Files to attach. They have the number of the request, which the mail that they are for also has.
    ChosenFiles(u64, Vec<PathBuf>),
    /// A picture from the web. It has the number of the request for the mail it belongs to, its place among
    /// the mail's pictures, and its file, or `None` if it couldn't be fetched.
    WebPicture(u64, usize, Option<PathBuf>),
    /// The user did something with our notification about this mail.
    NotificationUsed(Box<MailSummary>, UserResponse),
}

/// The setting for what to do with a mail that the user leaves before it is saved.
const UNSAVED_SETTING: &str = "whenLeftUnfinished";

/// Why the original of a mail was asked for.
enum OriginalPurpose {
    WriteDraft(DraftKind),
    /// To send a reply that the user has written in a notification about this mail.
    SendReply(Box<MailSummary>, String),
}

struct Pill {
    surroundings: Surroundings,
    texts: Texts,
    date_time_format: DateTimeFormat,
    instances: BTreeMap<String, Settings>,
    state_folder: PathBuf,
    waker: Waker,
    work: Work<WorkResult>,
    runtime_folder: TemporaryFolder,
    /// The attachments of the drafts that the user goes on writing.
    draft_files: TemporaryFolder,
    account: Option<Account>,
    account_worker: Option<AccountWorker>,
    contacts: SharedContacts,
    /// The senders whose pictures from the web are shown without asking.
    trusted_senders: BTreeSet<String>,
    account_state: AccountState,
    /// Why new mail doesn't come although the pill is connected.
    new_mail_problem: Option<String>,
    /// When the pill tries to unlock by itself, as [`uptime_ms`] counts.
    next_unlock_at: i64,
    /// The pill waits for the answer to a try to unlock.
    is_unlocking: bool,
    /// How many times in a row the server couldn't be reached.
    failed_connections: usize,
    unread_count: usize,
    newest_unread: Vec<MailSummary>,
    card: CardState,
    open_places: HashMap<Place, Part>,
    screen_rows: u16,
    /// The number of the last request. `last_list_request` and `last_mail_request` are the numbers of the
    /// last request for a list and for a mail, so that answers to older ones can be ignored.
    last_request: u64,
    last_list_request: u64,
    last_mail_request: u64,
    /// The number of the request that gave the mail on the card. Pictures from the web are for this mail.
    request_of_opened_mail: u64,
    /// The list may not be the same as on the server any more.
    is_list_stale: bool,
    original_requests: HashMap<u64, OriginalPurpose>,
    /// The mails that the user has left, until they are sent or their drafts are saved.
    left_editors: Vec<DraftEditor>,
    /// The mails that wait until the user is done with the mail in the card, and a message to show with them. They
    /// couldn't be sent or saved after the user had left them, or the user is choosing files for them.
    waiting_editors: Vec<(DraftEditor, String)>,
    /// The replies from notifications that are being sent, by the number of the request.
    quick_replies: HashMap<u64, Draft>,
    sent_views: HashMap<(String, Part), View>,
}

fn main() -> io::Result<()> {
    if files::run_if_file_chooser() {
        return Ok(());
    }
    // This must be done before the pill has a password in its memory.
    ostrobar_pill::protect_memory();
    let mut bar = Bar::connect();
    let waker = bar.waker()?;
    let mut pill = Pill::new(waker);
    loop {
        match bar.next_until(pill.next_wake())? {
            NextEvent::End => return Ok(()),
            NextEvent::Wake => pill.handle_wake(&bar)?,
            NextEvent::Message(message) => pill.handle_message(&bar, *message)?,
        }
        pill.send_views(&bar)?;
    }
}

fn inbox_query() -> ListQuery {
    ListQuery { folder: INBOX.into(), ..ListQuery::default() }
}

impl Pill {
    fn new(waker: Waker) -> Self {
        let surroundings = Surroundings::default();
        Self {
            texts: load_texts(&surroundings),
            date_time_format: DateTimeFormat::new(&surroundings, &Settings::default()),
            surroundings,
            instances: BTreeMap::new(),
            state_folder: PathBuf::new(),
            work: Work::new(waker.clone()),
            waker,
            runtime_folder: TemporaryFolder::new("mail"),
            draft_files: TemporaryFolder::new("mail-drafts"),
            account: None,
            account_worker: None,
            contacts: Arc::new(Mutex::new(Contacts::default())),
            trusted_senders: BTreeSet::new(),
            account_state: AccountState::NoAccount,
            new_mail_problem: None,
            next_unlock_at: 0,
            is_unlocking: false,
            failed_connections: 0,
            unread_count: 0,
            newest_unread: Vec::new(),
            card: CardState { list_query: inbox_query(), ..CardState::default() },
            open_places: HashMap::new(),
            screen_rows: 0,
            last_request: 0,
            last_list_request: 0,
            last_mail_request: 0,
            request_of_opened_mail: 0,
            is_list_stale: true,
            original_requests: HashMap::new(),
            left_editors: Vec::new(),
            waiting_editors: Vec::new(),
            quick_replies: HashMap::new(),
            sent_views: HashMap::new(),
        }
    }

    fn t(&self, key: &str) -> String {
        self.texts.t(key, &[])
    }

    fn send_job(&self, job: Job) {
        if let Some(mail_thread) = &self.account_worker {
            mail_thread.send_job(job);
        }
    }

    fn next_request(&mut self) -> u64 {
        self.last_request += 1;
        self.last_request
    }

    /// Whether the pill is on a bar, and doesn't only run as a service.
    fn is_on_bar(&self) -> bool {
        !self.surroundings.runs_in_background && !self.instances.is_empty()
    }

    fn next_wake(&self) -> Option<i64> {
        self.unlocks_by_itself().then(|| now().saturating_add(self.next_unlock_at - uptime_ms()))
    }

    /// Whether the pill tries to unlock by itself when the time comes. If not, it is connected or waits for something else.
    fn unlocks_by_itself(&self) -> bool {
        !self.is_unlocking
            && matches!(
                self.account_state,
                AccountState::Locked | AccountState::NoConnection(_) | AccountState::LoginDelayed(_)
            )
    }

    fn send_hello(&mut self, bar: &Bar, surroundings: Surroundings) -> io::Result<()> {
        self.texts = load_texts(&surroundings);
        self.date_time_format = DateTimeFormat::new(&surroundings, &Settings::default());
        self.surroundings = surroundings;
        let make_receiver = |id: &str, types: &[&str], questions: &[&str]| Receiver {
            id: id.into(),
            types: types.iter().map(ToString::to_string).collect(),
            questions: questions.iter().map(ToString::to_string).collect(),
            label: self.texts.t("mail", &[]),
            icon: "mail".into(),
            shows: false,
        };
        let receivers = vec![
            make_receiver(OWN_NOTIFICATION_RECEIVER, &[], &[OWN_NOTIFICATION_QUESTION]),
            make_receiver(COMPOSE_RECEIVER, &other_programs::ACCEPTED_TYPES, &[]),
        ];
        bar.send_hello(&COMMANDS, receivers)
    }

    /// Reads the account if that hasn't been done, since the user may have added one by now.
    fn start_account(&mut self) {
        if self.account_worker.is_some() {
            return;
        }
        let Some(account) = account::read_account() else { return };
        *lock_contacts(&self.contacts) = Contacts::read(&self.state_folder, &account.address());
        let (runtime_folder, draft_files) = (self.runtime_folder.clone(), self.draft_files.clone());
        let (contacts, waker) = (self.contacts.clone(), self.waker.clone());
        self.account_worker =
            Some(AccountWorker::start(account.clone(), contacts, runtime_folder, draft_files, waker));
        self.account = Some(account);
        self.account_state = AccountState::Locked;
        self.unlock(false);
    }

    fn unlock(&mut self, prompt: bool) {
        self.next_unlock_at = uptime_ms() + UNLOCK_CHECK_INTERVAL_MS;
        self.is_unlocking = true;
        self.send_job(Job::Unlock { prompt });
    }

    fn handle_message(&mut self, bar: &Bar, message: ToPill) -> io::Result<()> {
        match message {
            ToPill::Hello { instances, surroundings, state_dir, .. } => {
                self.instances = instances;
                self.state_folder = PathBuf::from(state_dir);
                self.trusted_senders = file::read(&self.state_folder.join("trusted-senders.json"));
                self.send_hello(bar, surroundings)?;
                self.start_account();
            }
            ToPill::Settings { instances } => {
                self.sent_views.retain(|(name, _), _| instances.contains_key(name));
                self.instances = instances;
            }
            ToPill::Surroundings { surroundings } if surroundings != self.surroundings => {
                self.send_hello(bar, surroundings)?;
            }
            ToPill::Opened { place, part, rows } => {
                self.screen_rows = rows;
                self.start_account();
                let previous_part = self.open_places.insert(place, part);
                if part == Part::Full {
                    if self.unlocks_by_itself() && self.failed_connections > 0 {
                        self.unlock(false);
                    }
                    self.refresh_if_stale();
                    // The mail came before the card had opened. The card is opened again to move the keyboard
                    // focus to the mail.
                    let has_just_opened = previous_part != Some(Part::Full);
                    if has_just_opened && self.card.opened_mail.is_some() && self.wants_focus_on_mail() {
                        self.show_and_focus(bar)?;
                    }
                }
            }
            ToPill::Closed { place, .. } => {
                self.open_places.remove(&place);
                if !self.is_open() {
                    self.card.message.clear();
                    self.card.focus_id = None;
                    self.card.delete_question = None;
                    self.save_and_pause_editor();
                    if self.card.editor.as_ref().is_some_and(DraftEditor::is_unused) {
                        self.card.editor = None;
                    }
                }
            }
            ToPill::Action { place, action, value } => self.handle_action(bar, &place, &action, value)?,
            ToPill::Key { place, action, at: focused_id } => {
                let action = action.strip_prefix("mail.").unwrap_or(&action).to_owned();
                self.run_shortcut(bar, &place, &action, focused_id.as_deref())?;
            }
            ToPill::Call { request, command, .. } => {
                self.run_command(bar, &command)?;
                bar.reply(request, true, "")?;
            }
            ToPill::Question { request, question, data, .. } => {
                // Only while the pill is on the bar, because its tab then shows the new mail.
                let is_ours = question == OWN_NOTIFICATION_QUESTION
                    && self.is_on_bar()
                    && data["entry"] == DESKTOP_ENTRY;
                let answer = if is_ours { true.into() } else { Json::Null };
                bar.send(&FromPill::Answer { request, answer })?;
            }
            ToPill::Parcel { request, parcel, .. } => {
                let draft = other_programs::draft_from_parcel(&parcel, &self.date_time_format);
                let info = draft.is_some().then(String::new);
                bar.send(&FromPill::Receipt { request, info, reason: String::new() })?;
                if let Some(draft) = draft {
                    self.compose_mail(bar, draft)?;
                }
            }
            ToPill::ParcelState { request, .. } => {
                bar.send(&FromPill::ParcelState { request, state: ParcelState::Unknown })?;
            }
            ToPill::ForgetUser => {
                lock_contacts(&self.contacts).forget_all();
                self.trusted_senders.clear();
                file::save(&self.state_folder.join("trusted-senders.json"), &self.trusted_senders);
            }
            _ => {}
        }
        Ok(())
    }

    fn is_open(&self) -> bool {
        self.open_places.values().any(|part| *part == Part::Full)
    }

    /// Whether the keyboard focus should be on the open mail.
    fn wants_focus_on_mail(&self) -> bool {
        self.card.editor.is_none() && self.card.focus_id.as_deref() == Some("head")
    }

    /// Called when the full card opens. Reads the list and the folders again if something is new.
    fn refresh_if_stale(&mut self) {
        if self.account_state == AccountState::Connected
            && (self.is_list_stale || self.card.new_mail_count > 0)
        {
            self.reload_list();
            self.send_job(Job::ReadFolders);
        }
    }

    /// Opens the full card, with the keyboard focus where the view says.
    fn show_and_focus(&mut self, bar: &Bar) -> io::Result<()> {
        self.send_views(bar)?;
        let place =
            self.open_places.iter().find(|(_, part)| **part == Part::Full).map(|(place, _)| place.clone());
        let first_place = || self.instances.keys().next().cloned().map(Place::for_instance);
        match place.or_else(first_place) {
            Some(place) => bar.open_card(place, Part::Full),
            None => Ok(()),
        }
    }

    fn mail_program(&self) -> String {
        let program =
            self.instances.values().find_map(|settings| settings.get("client")?.as_str().map(str::trim));
        program.filter(|program| !program.is_empty()).unwrap_or("aerc").into()
    }

    fn run_command(&mut self, bar: &Bar, command: &str) -> io::Result<()> {
        match command {
            "unlock" => self.unlock(true),
            "compose" => self.compose_mail(bar, Draft::default())?,
            _ if !self.is_on_bar() => other_programs::open_mail_program(&self.mail_program(), ""),
            "fullscreen" => {
                self.card.is_full_screen = !self.is_open() || !self.card.is_full_screen;
                self.show_and_focus(bar)?;
            }
            _ => match self.open_places.keys().next() {
                Some(place) => bar.close_card(place)?,
                None => self.show_and_focus(bar)?,
            },
        }
        Ok(())
    }

    fn compose_mail(&mut self, bar: &Bar, draft: Draft) -> io::Result<()> {
        if !self.is_on_bar() {
            other_programs::open_mail_program(&self.mail_program(), &other_programs::mailto_link(&draft));
            return Ok(());
        }
        self.start_or_continue_editor(draft);
        self.show_and_focus(bar)
    }

    /// Starts writing a draft. If the new draft is empty and the user has already started another, that one
    /// is shown again instead, so that nothing is lost.
    fn start_or_continue_editor(&mut self, draft: Draft) {
        if !draft.is_empty() {
            self.save_draft();
        }
        let previous_editor = self.card.editor.take();
        let (continued_editor, left_editor) = match previous_editor {
            Some(editor) if draft.is_empty() && !editor.is_unused() && !editor.is_sending() => {
                (Some(editor), None)
            }
            editor => (None, editor),
        };
        match left_editor {
            Some(editor) if editor.is_sending() => self.left_editors.push(editor),
            Some(editor) if !editor.file_requests.is_empty() => {
                self.waiting_editors.push((editor, String::new()));
            }
            editor => self.left_editors.extend(editor.filter(|editor| editor.is_saving)),
        }
        let mut editor = continued_editor.unwrap_or_else(|| DraftEditor {
            shows_cc: !draft.cc.is_empty(),
            saved_draft: draft.clone(),
            draft,
            ..DraftEditor::default()
        });
        (editor.save_question, editor.asks_to_continue) = (None, false);
        self.card.field_version += 1;
        let field_version = self.card.field_version;
        let first_field = if editor.draft.to.is_empty() { "to" } else { "body" };
        self.card.focus_id = Some(format!("{first_field}:{field_version}"));
        self.card.message.clear();
        self.card.editor = Some(DraftEditor { shown_draft: editor.draft.clone(), field_version, ..editor });
    }

    /// Called when the card has closed. Saves the draft, and has the fields show all of it when the card opens
    /// again, since they are then new.
    fn save_and_pause_editor(&mut self) {
        self.save_draft();
        if let Some(editor) = &mut self.card.editor {
            editor.save_question = None;
            editor.asks_to_continue = !editor.is_sending() && !editor.saved_ids.is_empty();
            if editor.asks_to_continue {
                self.card.focus_id = Some("goOn".into());
            }
            editor.shown_draft.clone_from(&editor.draft);
        }
    }

    /// Saves the draft on the server, if the user has written something in it since the last time.
    fn save_draft(&mut self) {
        let (Some(account), Some(editor)) = (&self.account, &mut self.card.editor) else { return };
        if editor.is_sending() || editor.draft.is_empty() || editor.draft == editor.saved_draft {
            return;
        }
        let (id, old_ids) = (draft::new_draft_id(account), editor.saved_ids.clone());
        editor.saved_ids.push(id.clone());
        editor.is_saving = true;
        editor.saved_draft.clone_from(&editor.draft);
        let draft = Box::new(editor.draft.clone());
        self.send_job(Job::SaveDraft { draft, id, old_ids });
    }

    fn reload_list(&mut self) {
        // Reads as many as there were, so that the list doesn't get shorter while the user reads it.
        let count = self.card.page.mails.len().max(PAGE_SIZE);
        self.request_list(0, count);
    }

    fn request_list(&mut self, skip: usize, count: usize) {
        self.last_list_request = self.next_request();
        self.card.is_loading = true;
        (self.is_list_stale, self.card.new_mail_count) =
            (false, if skip == 0 { 0 } else { self.card.new_mail_count });
        self.send_job(Job::ReadList {
            request: self.last_list_request,
            list_query: self.card.list_query.clone(),
            skip,
            count,
        });
    }

    /// Shows another folder, filter or search.
    fn show_list(&mut self, list_query: ListQuery) {
        self.card.list_query = list_query;
        self.card.page = account_worker::Page::default();
        self.card.delete_question = None;
        self.card.selected_uid = 0;
        self.card.focus_id = Some("list".into());
        self.request_list(0, PAGE_SIZE);
    }

    fn open_mail(&mut self, folder: &str, uid: u32) {
        self.last_mail_request = self.next_request();
        self.card.delete_question = None;
        (self.card.is_opening, self.card.selected_uid) = (true, uid);
        self.card.editor = self.card.editor.take().filter(|editor| !editor.is_unused());
        self.send_job(Job::OpenMail { request: self.last_mail_request, folder: folder.into(), uid });
    }

    /// Returns the mail that a shortcut is about. If the keyboard focus is on the list, it is the chosen mail
    /// there, and otherwise the open one. If that one doesn't exist, it is the other.
    fn target_mail(&self, focused_id: Option<&str>) -> Option<(String, u32)> {
        let folder = &self.card.page.folder;
        let listed_mail = self.card.page.mails.iter().find(|mail| mail.uid == self.card.selected_uid);
        let listed_mail = listed_mail.map(|mail| (folder.clone(), mail.uid));
        let opened_mail = self.card.opened_mail.as_ref().map(|mail| (mail.folder.clone(), mail.uid));
        if focused_id == Some("list") { listed_mail.or(opened_mail) } else { opened_mail.or(listed_mail) }
    }

    fn handle_action(
        &mut self,
        bar: &Bar,
        place: &Place,
        action: &str,
        value: Option<ElementValue>,
    ) -> io::Result<()> {
        let typed_text = if let Some(ElementValue::Text(text)) = value { text } else { String::new() };
        let (action_name, argument) = action.split_once(':').unwrap_or((action, ""));
        let number = argument.parse::<usize>().ok();
        let list_query = self.card.list_query.clone();
        match action_name {
            "unlock" => self.unlock(true),
            "openUnread" => {
                if let Some(uid) = number {
                    self.open_mail(INBOX, uid as u32);
                    self.card.focus_id = Some("head".into());
                    self.show_and_focus(bar)?;
                }
            }
            "folder" => {
                if let Some(folder) = number.and_then(|i| self.card.folders.get(i)) {
                    let folder = folder.name.clone();
                    self.card.field_version += 1;
                    self.show_list(ListQuery { folder, ..ListQuery::default() });
                }
            }
            "filter" => {
                let filter = Filter::ALL.into_iter().find(|(_, key)| *key == argument);
                let filter = filter.map_or_else(Filter::default, |(filter, _)| filter);
                self.show_list(ListQuery { filter, ..list_query });
            }
            "search" => {
                self.show_list(ListQuery { search_text: typed_text.trim().into(), ..list_query });
                self.show_and_focus(bar)?;
            }
            "markMoved" => {
                self.card.selected_uid = typed_text.parse().unwrap_or(self.card.selected_uid);
            }
            "open" => {
                if let Ok(uid) = typed_text.parse() {
                    self.open_listed_mail(uid);
                }
            }
            "more" => self.request_list(self.card.page.mails.len(), PAGE_SIZE),
            "link" => {
                if let Some(link) = number.and_then(|i| self.link_addresses().nth(i)) {
                    self.open_link(bar, &link)?;
                }
            }
            "file" | "save" => self.save_attachment(argument.parse().ok(), action_name == "file"),
            "pictures" => self.fetch_web_pictures(),
            "always" => {
                if let Some(mail) = &self.card.opened_mail {
                    self.trusted_senders.insert(mail.from.address.to_lowercase());
                    file::save(&self.state_folder.join("trusted-senders.json"), &self.trusted_senders);
                }
                self.fetch_web_pictures();
            }
            "to" | "cc" | "subject" | "body" if argument.is_empty() => {
                self.update_draft_field(action_name, typed_text)
            }
            "person" => self.add_suggested_person(&typed_text),
            "withCc" => {
                if let Some(editor) = &mut self.card.editor {
                    editor.shows_cc = true;
                    self.card.focus_id = Some(format!("cc:{}", editor.field_version));
                    self.show_and_focus(bar)?;
                }
            }
            "drop" => {
                if let (Some(editor), Some(i)) = (&mut self.card.editor, number)
                    && i < editor.draft.attached_files.len()
                {
                    editor.draft.attached_files.remove(i);
                }
            }
            "attach" => {
                if let Some(request) = self.start_file_request() {
                    let title = self.t("attach_files");
                    self.work.start(move || {
                        WorkResult::ChosenFiles(request, files::choose_in_own_process(&title))
                    });
                    bar.close_card_for_window(place)?;
                }
            }
            "send" => {
                if !typed_text.is_empty() {
                    self.update_draft_field("body", typed_text);
                }
                self.send_mail(bar)?;
            }
            "cancel" => self.cancel_writing(bar, place)?,
            "confirmDelete" | "keepMail" => {
                self.answer_delete_question(bar, action_name == "confirmDelete")?
            }
            "leave" | "stay" | "dontAsk" | "goOn" | "keep" | "discard" => {
                self.handle_draft_answer(bar, place, action_name, argument)?
            }
            _ => self.run_shortcut(bar, place, action_name, None)?,
        }
        Ok(())
    }

    /// Opens a mail in the list. A draft is opened to be written further.
    fn open_listed_mail(&mut self, uid: u32) {
        let folder = self.card.page.folder.clone();
        let is_draft =
            self.card.folders.iter().any(|listed_folder| {
                listed_folder.name == folder && listed_folder.role == FolderRole::Drafts
            });
        if is_draft {
            self.last_mail_request = self.next_request();
            // The answer to an earlier request for a mail is ignored from now on.
            (self.card.is_opening, self.card.selected_uid) = (false, uid);
            self.send_job(Job::OpenDraft { request: self.last_mail_request, folder, uid });
        } else {
            self.card.focus_id = Some("head".into());
            self.open_mail(&folder, uid);
        }
    }

    /// Notes that the user is choosing files for the mail in the card. Returns the number of the request.
    fn start_file_request(&mut self) -> Option<u64> {
        let request = self.next_request();
        self.card.editor.as_mut()?.file_requests.push(request);
        Some(request)
    }

    /// Attaches the files to the mail that they were chosen for. The user may be writing another by now.
    fn attach_chosen_files(&mut self, bar: &Bar, request: u64, files: Vec<PathBuf>) -> io::Result<()> {
        let has_request = |editor: &DraftEditor| editor.file_requests.contains(&request);
        let is_writing_another = self.card.editor.as_ref().is_some_and(|editor| !has_request(editor));
        let waiting_editors = self.waiting_editors.iter_mut().map(|(editor, _)| editor);
        let mut editors = self.card.editor.iter_mut().chain(waiting_editors);
        let Some(editor) = editors.find(|editor| has_request(editor)) else {
            return Ok(());
        };
        editor.file_requests.retain(|file_request| *file_request != request);
        editor.draft.attached_files.extend(files);
        // The fields are created again, so they need what the user has typed in them.
        editor.shown_draft = editor.draft.clone();
        // The card only closed so that the user could choose the files.
        editor.asks_to_continue = false;
        if is_writing_another {
            return Ok(());
        }
        self.show_waiting_editor();
        self.card.focus_id = Some("attach".into());
        self.show_and_focus(bar)
    }

    /// The user has answered whether to delete the mail for good.
    fn answer_delete_question(&mut self, bar: &Bar, is_confirmed: bool) -> io::Result<()> {
        let Some(DeleteQuestion { folder, uid, .. }) = self.card.delete_question.take() else {
            return Ok(());
        };
        if is_confirmed {
            self.remove_from_list(&folder, uid);
            self.send_job(Job::DeleteForGood { folder, uid });
        } else {
            self.focus_on_mail_or_list();
        }
        self.show_and_focus(bar)
    }

    /// The user wants to leave the mail that they are writing. If something in it isn't saved, the setting says
    /// what to do.
    fn cancel_writing(&mut self, bar: &Bar, place: &Place) -> io::Result<()> {
        let Some(editor) = &mut self.card.editor else { return Ok(()) };
        let is_changed =
            !editor.is_sending() && !editor.draft.is_empty() && editor.draft != editor.saved_draft;
        let settings = self.instances.get(&place.instance);
        match settings.map(|settings| text_setting(settings, UNSAVED_SETTING)).unwrap_or_default() {
            _ if !is_changed => self.leave_editor(bar, false),
            SAVE => self.leave_editor(bar, true),
            DISCARD => self.leave_editor(bar, false),
            _ => {
                editor.save_question = Some(false);
                self.card.message.clear();
                self.card.focus_id = Some("saveDraft".into());
                self.show_and_focus(bar)
            }
        }
    }

    /// The user has answered the question that `cancel_writing` asks, or the one when the card opens again.
    fn handle_draft_answer(
        &mut self,
        bar: &Bar,
        place: &Place,
        action_name: &str,
        argument: &str,
    ) -> io::Result<()> {
        match action_name {
            "leave" => {
                let is_always =
                    self.card.editor.as_ref().is_some_and(|editor| editor.save_question == Some(true));
                if is_always {
                    self.save_answer_as_setting(bar, place, argument)?;
                }
                self.leave_editor(bar, argument == SAVE)?;
            }
            "keep" => self.leave_editor(bar, true)?,
            "discard" => {
                let saved_ids = self.card.editor.take().map(|editor| editor.saved_ids).unwrap_or_default();
                self.send_job(Job::DiscardDrafts(saved_ids));
                self.leave_editor(bar, false)?;
                self.card.message = self.t("deleted");
                self.refresh_drafts();
            }
            "stay" | "goOn" => {
                if let Some(editor) = &mut self.card.editor {
                    (editor.save_question, editor.asks_to_continue) = (None, false);
                    self.card.focus_id = Some(format!("body:{}", editor.field_version));
                    self.show_and_focus(bar)?;
                }
            }
            "dontAsk" => {
                if let Some(remembers_answer) =
                    self.card.editor.as_mut().and_then(|editor| editor.save_question.as_mut())
                {
                    *remembers_answer = !*remembers_answer;
                }
            }
            _ => {}
        }
        Ok(())
    }

    /// Goes back to the mails. A draft that was saved before stays as it is if this one isn't saved.
    fn leave_editor(&mut self, bar: &Bar, should_save: bool) -> io::Result<()> {
        if should_save {
            // If it is already saved, nothing more comes from the server to tell about.
            let is_saved = |editor: &DraftEditor| !editor.is_saving && editor.draft == editor.saved_draft;
            if self.card.editor.as_ref().is_some_and(is_saved) {
                self.card.message = self.t("saved_in_drafts");
            }
            self.save_draft();
        }
        // If the server can't save what the user has written, the mail is shown again.
        let is_needed = |editor: &DraftEditor| {
            editor.is_sending() || editor.is_saving && (should_save || editor.draft == editor.saved_draft)
        };
        self.left_editors.extend(self.card.editor.take().filter(is_needed));
        self.focus_on_mail_or_list();
        self.show_waiting_editor();
        self.show_and_focus(bar)
    }

    fn focus_on_mail_or_list(&mut self) {
        let focus_id = if self.card.opened_mail.is_some() { "head" } else { "list" };
        self.card.focus_id = Some(focus_id.into());
    }

    /// Shows one of the mails that wait, if there is one and the user isn't writing another.
    fn show_waiting_editor(&mut self) {
        if self.card.editor.is_some() {
            return;
        }
        let Some((editor, message)) = self.waiting_editors.pop() else { return };
        self.card.field_version += 1;
        let field_version = self.card.field_version;
        self.card.editor = Some(DraftEditor {
            shown_draft: editor.draft.clone(),
            field_version,
            save_question: None,
            ..editor
        });
        self.card.focus_id = Some(format!("body:{field_version}"));
        if !message.is_empty() {
            self.card.message = message;
        }
    }

    /// Changes the setting for what to do with a mail that isn't saved, so that the user isn't asked again.
    fn save_answer_as_setting(&mut self, bar: &Bar, place: &Place, answer: &str) -> io::Result<()> {
        let instance = place.instance.clone();
        // It is changed here right away, as it will be when the bar sends the new settings.
        if let Some(settings) = self.instances.get_mut(&instance) {
            settings.insert(UNSAVED_SETTING.into(), answer.into());
        }
        bar.send(&FromPill::Set { instance, setting: UNSAVED_SETTING.into(), value: answer.into() })
    }

    /// Does what a shortcut stands for. Many of the buttons use this too.
    fn run_shortcut(
        &mut self,
        bar: &Bar,
        place: &Place,
        action: &str,
        focused_id: Option<&str>,
    ) -> io::Result<()> {
        let target_mail = self.target_mail(focused_id);
        match action {
            "reply" | "replyAll" | "forward" => {
                let Some((folder, uid)) = target_mail else { return Ok(()) };
                let kind = match action {
                    "reply" => DraftKind::Reply,
                    "replyAll" => DraftKind::ReplyAll,
                    _ => DraftKind::Forward,
                };
                let request = self.next_request();
                self.original_requests.insert(request, OriginalPurpose::WriteDraft(kind));
                self.send_job(Job::ReadOriginal { request, folder, uid });
            }
            // This is Ctrl+Enter in one of the fields above the mail's text. The text itself sends its own action.
            "send" => self.send_mail(bar)?,
            "compose" => {
                self.start_or_continue_editor(Draft::default());
                self.show_and_focus(bar)?;
            }
            // The question is about one mail, and the keyboard may be on another by now.
            "delete" | "deleteForGood" | "archive" if self.card.delete_question.is_some() => {}
            // The shortcut is the same in the trash as elsewhere.
            "delete" | "deleteForGood"
                if target_mail.as_ref().is_some_and(|(folder, _)| is_trash(&self.card.folders, folder)) =>
            {
                if let Some((folder, uid)) = target_mail {
                    let subject = self.subject_of(&folder, uid);
                    self.card.delete_question = Some(DeleteQuestion { folder, uid, subject });
                    self.card.message.clear();
                    self.card.focus_id = Some("keepMail".into());
                    self.show_and_focus(bar)?;
                }
            }
            "archive" | "delete" => {
                if let Some((folder, uid)) = target_mail {
                    self.remove_from_list(&folder, uid);
                    // A screen reader says a message only when it changes, so the one before goes away first.
                    self.card.message.clear();
                    let target = if action == "archive" { MoveTarget::Archive } else { MoveTarget::Trash };
                    self.send_job(Job::Move { folder, uid, target });
                    self.show_and_focus(bar)?;
                }
            }
            "read" | "star" => {
                if let Some((folder, uid)) = target_mail {
                    self.toggle_mark(folder, uid, if action == "read" { Mark::Seen } else { Mark::Starred });
                }
            }
            "unreadOnly" => {
                let new_filter =
                    if self.card.list_query.filter == Filter::Unread { Filter::All } else { Filter::Unread };
                self.show_list(ListQuery { filter: new_filter, ..self.card.list_query.clone() });
            }
            "search" => {
                self.card.focus_id = Some(format!("search:{}", self.card.field_version));
                self.show_and_focus(bar)?;
            }
            "refresh" => {
                self.reload_list();
                self.send_job(Job::ReadFolders);
                self.send_job(Job::ReadUnread);
            }
            "fullscreen" | "whole" => self.card.is_full_screen = !self.card.is_full_screen,
            "next" | "previous" => {
                let mails = &self.card.page.mails;
                let current_index = mails.iter().position(|mail| mail.uid == self.card.selected_uid);
                let next_index = match current_index {
                    None => 0,
                    Some(i) if action == "next" => i + 1,
                    Some(i) => i.saturating_sub(1),
                };
                if let Some(mail) = mails.get(next_index) {
                    let (folder, uid) = (self.card.page.folder.clone(), mail.uid);
                    if self.card.opened_mail.is_some() && focused_id != Some("list") {
                        self.open_mail(&folder, uid);
                    }
                    self.card.selected_uid = uid;
                }
            }
            "link" => {
                let paragraph = focused_id.and_then(|id| id.strip_prefix("p:")).unwrap_or("0").to_owned();
                let first_link = self.first_link(&paragraph);
                if let Some(link) = first_link {
                    self.open_link(bar, &link)?;
                }
            }
            _ => eprintln!("{}: nothing does \"{action}\"", place.instance),
        }
        Ok(())
    }

    /// Returns where the links in the open mail go, in order.
    fn link_addresses(&self) -> impl Iterator<Item = String> {
        let mail = self.card.opened_mail.as_ref();
        let pieces = mail.map(|mail| html::split_into_pieces(&mail.body, &mail.links)).unwrap_or_default();
        pieces.into_iter().filter_map(|piece| match piece {
            html::TextPiece::Link(_, address) => Some(address),
            _ => None,
        })
    }

    /// Returns the first link in one of the mail's paragraphs. `paragraph` is its number in the view.
    fn first_link(&self, paragraph_number: &str) -> Option<String> {
        let mail = self.card.opened_mail.as_ref()?;
        let paragraphs = view::split_paragraphs(&mail.body);
        let paragraph_text = paragraphs.get(paragraph_number.parse::<usize>().ok()?)?;
        html::split_into_pieces(paragraph_text, &mail.links).into_iter().find_map(|piece| match piece {
            html::TextPiece::Link(_, address) => Some(address),
            _ => None,
        })
    }

    fn open_link(&mut self, bar: &Bar, link: &str) -> io::Result<()> {
        match link.strip_prefix("mailto:") {
            Some(address) => {
                let address = address.split('?').next().unwrap_or_default().into();
                self.compose_mail(bar, Draft { to: address, ..Draft::default() })
            }
            None => {
                web::open_in_browser(link);
                self.close_card(bar)
            }
        }
    }

    fn close_card(&self, bar: &Bar) -> io::Result<()> {
        self.open_places.keys().try_for_each(|place| bar.close_card_for_window(place))
    }

    fn save_attachment(&mut self, part_number: Option<u32>, should_open: bool) {
        let mail = self.card.opened_mail.as_ref();
        let attachment = mail.and_then(|mail| {
            mail.attachments.iter().find(|attachment| Some(attachment.part_number) == part_number)
        });
        if let (Some(mail), Some(attachment)) = (mail, attachment) {
            let (folder, uid, name) = (mail.folder.clone(), mail.uid, attachment.name.clone());
            self.card.message.clear();
            self.send_job(Job::SaveAttachment {
                folder,
                uid,
                part_number: attachment.part_number,
                name,
                should_open,
            });
        }
    }

    /// Fetches the open mail's pictures from the web. The senders can then see that the mail has been read,
    /// so this is only done when the user wants it.
    fn fetch_web_pictures(&mut self) {
        let Some(mail) = &self.card.opened_mail else { return };
        for (i, picture) in mail.pictures.iter().enumerate().take(MAX_WEB_PICTURES) {
            let MailPicture::OnWeb(address, _) = picture else { continue };
            let (request, runtime_folder, address) =
                (self.request_of_opened_mail, self.runtime_folder.clone(), address.clone());
            self.work.start(move || {
                let saved_file = runtime_folder.save(&format!("web-{request}-{i}"), |path| {
                    let agent = web::user_agent("mail");
                    web::download(&address, &agent, path).map_err(|e| io::Error::other(format!("{e:?}")))
                });
                WorkResult::WebPicture(
                    request,
                    i,
                    saved_file.map_err(|e| eprintln!("a picture from the web: {e}")).ok(),
                )
            });
        }
    }

    fn update_draft_field(&mut self, field: &str, text: String) {
        let Some(editor) = &mut self.card.editor else { return };
        self.card.message.clear();
        let draft = &mut editor.draft;
        match field {
            "subject" => draft.subject = text,
            "body" => draft.body = text,
            _ => {
                // The user is typing what comes after the last comma.
                let last_typed_person = text.rsplit(',').next().unwrap_or_default().to_owned();
                editor.suggestions = lock_contacts(&self.contacts).suggest_people(&last_typed_person);
                editor.is_suggesting_cc = field == "cc";
                if editor.is_suggesting_cc { draft.cc = text } else { draft.to = text }
            }
        }
        if matches!(field, "subject" | "body") {
            editor.suggestions.clear();
        }
        // The last of what was typed may come after the card has closed.
        if !self.is_open() {
            self.save_and_pause_editor();
        }
    }

    /// Replaces what the user has typed of a name with the suggestion.
    fn add_suggested_person(&mut self, suggestion_number: &str) {
        let Some(editor) = &mut self.card.editor else { return };
        let Some(person) = suggestion_number.parse::<usize>().ok().and_then(|i| editor.suggestions.get(i))
        else {
            return;
        };
        let name_and_address = person.name_and_address();
        let complete_last_person = |text: &str| {
            let earlier_people = text
                .rsplit_once(',')
                .map_or(String::new(), |(earlier_people, _)| format!("{earlier_people}, "));
            format!("{earlier_people}{name_and_address}, ")
        };
        if editor.is_suggesting_cc {
            editor.draft.cc = complete_last_person(&editor.draft.cc);
            editor.shown_draft.cc.clone_from(&editor.draft.cc);
        } else {
            editor.draft.to = complete_last_person(&editor.draft.to);
            editor.shown_draft.to.clone_from(&editor.draft.to);
        }
        editor.suggestions.clear();
    }

    /// Sends the draft. If it has no subject, the user is first asked for one.
    fn send_mail(&mut self, bar: &Bar) -> io::Result<()> {
        let request = self.next_request();
        let Some(editor) = &mut self.card.editor else { return Ok(()) };
        if editor.is_sending() {
            return Ok(());
        }
        if editor.draft.recipients().is_empty() {
            self.card.message = self.t("add_a_recipient");
            return Ok(());
        }
        if editor.draft.subject.trim().is_empty() && !editor.has_asked_for_subject {
            editor.has_asked_for_subject = true;
            self.card.focus_id = Some(format!("subject:{}", editor.field_version));
            self.card.message = self.t("ask_for_subject");
            return self.show_and_focus(bar);
        }
        editor.send_request = Some(request);
        let (draft, saved_ids) = (Box::new(editor.draft.clone()), editor.saved_ids.clone());
        self.card.message.clear();
        self.send_job(Job::Send { request, draft, saved_ids });
        Ok(())
    }

    fn subject_of(&self, folder: &str, uid: u32) -> String {
        let opened_mail = self.card.opened_mail.as_ref();
        let opened_mail = opened_mail.filter(|mail| mail.folder == folder && mail.uid == uid);
        let listed_mail = || self.card.page.mails.iter().find(|mail| mail.uid == uid);
        opened_mail
            .map(|mail| &mail.subject)
            .or_else(|| Some(&listed_mail()?.subject))
            .cloned()
            .unwrap_or_default()
    }

    /// Removes a mail from the list at once, before the server has done it. The next mail in the list is
    /// chosen.
    fn remove_from_list(&mut self, folder: &str, uid: u32) {
        let card = &mut self.card;
        if card.opened_mail.as_ref().is_some_and(|mail| mail.folder == folder && mail.uid == uid) {
            card.opened_mail = None;
        }
        card.focus_id = Some("list".into());
        if card.page.folder != folder {
            return;
        }
        if let Some(i) = card.page.mails.iter().position(|mail| mail.uid == uid) {
            card.page.mails.remove(i);
            card.page.total = card.page.total.saturating_sub(1);
            let next_mail = card.page.mails.get(i).or(card.page.mails.last());
            card.selected_uid = next_mail.map_or(0, |mail| mail.uid);
        }
    }

    fn toggle_mark(&mut self, folder: String, uid: u32, mark: Mark) {
        let card = &mut self.card;
        let opened_mail = card.opened_mail.as_mut().filter(|mail| mail.folder == folder && mail.uid == uid);
        let listed_mail =
            card.page.mails.iter_mut().find(|mail| mail.uid == uid).filter(|_| card.page.folder == folder);
        let is_on_after =
            |is_seen: bool, is_starred: bool| if mark == Mark::Seen { !is_seen } else { !is_starred };
        let is_on = match (&opened_mail, &listed_mail) {
            (Some(mail), _) => is_on_after(mail.is_seen, mail.is_starred),
            (None, Some(mail)) => is_on_after(mail.is_seen, mail.is_starred),
            (None, None) => return,
        };
        if let Some(mail) = opened_mail {
            *(if mark == Mark::Seen { &mut mail.is_seen } else { &mut mail.is_starred }) = is_on;
        }
        if let Some(mail) = listed_mail {
            *(if mark == Mark::Seen { &mut mail.is_seen } else { &mut mail.is_starred }) = is_on;
        }
        self.send_job(Job::Mark { folder, uid, mark, is_on });
    }

    fn handle_wake(&mut self, bar: &Bar) -> io::Result<()> {
        while let Some(result) = self.work.take_result() {
            match result {
                WorkResult::ChosenFiles(request, files) => self.attach_chosen_files(bar, request, files)?,
                WorkResult::WebPicture(request, i, file) => {
                    let mail =
                        self.card.opened_mail.as_mut().filter(|_| request == self.request_of_opened_mail);
                    if let Some(picture) = mail.and_then(|mail| mail.pictures.get_mut(i)) {
                        let description = if let MailPicture::OnWeb(_, description) = &*picture {
                            description.clone()
                        } else {
                            String::new()
                        };
                        *picture = file.map_or(MailPicture::Missing(description), MailPicture::Loaded);
                    }
                }
                WorkResult::NotificationUsed(mail, UserResponse::Clicked) if self.is_on_bar() => {
                    self.open_mail(INBOX, mail.uid);
                    self.card.focus_id = Some("head".into());
                    self.show_and_focus(bar)?;
                }
                WorkResult::NotificationUsed(_, UserResponse::Clicked) => {
                    other_programs::open_mail_program(&self.mail_program(), "")
                }
                WorkResult::NotificationUsed(mail, UserResponse::Replied(text)) => {
                    let (request, uid) = (self.next_request(), mail.uid);
                    self.original_requests.insert(request, OriginalPurpose::SendReply(mail, text));
                    self.send_job(Job::ReadOriginal { request, folder: INBOX.into(), uid });
                }
            }
        }
        while let Some(event) = self.account_worker.as_ref().and_then(AccountWorker::take_event) {
            self.handle_mail_event(bar, event)?;
        }
        if self.unlocks_by_itself() && uptime_ms() >= self.next_unlock_at {
            self.unlock(false);
        }
        Ok(())
    }

    /// Shows on the tab and in the card why there is no connection. When the pill waits for the user, it returns what a
    /// notification should tell, once: the user may not look at the tab, and a background service has none.
    fn handle_unlock_problem(&mut self, problem: UnlockProblem) -> Option<String> {
        self.is_unlocking = false;
        let sees_answer = self.is_on_bar() && self.account_state == AccountState::Connecting;
        let has_been_told = matches!(self.account_state, AccountState::Failed(_));
        let notification_text = match &problem {
            UnlockProblem::LoginRefused(error) if !sees_answer && !has_been_told => {
                Some(self.refused_login_text(error))
            }
            // The command is only run when the user has asked for it. On the bar, they see the answer there.
            UnlockProblem::Failed(error) if !self.is_on_bar() => {
                Some(self.text_with_command("password_command_failed_in_background", error))
            }
            _ => None,
        };
        self.account_state = match problem {
            UnlockProblem::PasswordNotAvailable => AccountState::Locked,
            UnlockProblem::Failed(problem) | UnlockProblem::LoginRefused(problem) => {
                AccountState::Failed(problem)
            }
            UnlockProblem::NoConnection(problem) => {
                self.failed_connections += 1;
                self.next_unlock_at =
                    uptime_ms() + retry_pause_ms(self.failed_connections, MAX_CONNECTION_PAUSE_MS);
                AccountState::NoConnection(problem)
            }
            UnlockProblem::LoginDelayed { problem, next_try_at } => {
                self.next_unlock_at = next_try_at;
                AccountState::LoginDelayed(problem)
            }
        };
        notification_text
    }

    /// Tells that the server refuses the password, and what to do about it.
    fn refused_login_text(&self, error: &str) -> String {
        if self.is_on_bar() {
            let button = self.t("unlock");
            let values = [("button", button.as_str().into()), ("error", error.into())];
            self.texts.t("login_refused", &values)
        } else {
            self.text_with_command("login_refused_in_background", error)
        }
    }

    /// Returns a text that tells which command makes a background service try again.
    fn text_with_command(&self, key: &str, error: &str) -> String {
        let values = [("command", UNLOCK_COMMAND.into()), ("error", error.into())];
        self.texts.t(key, &values).trim_end().to_owned()
    }

    fn handle_mail_event(&mut self, bar: &Bar, event: MailEvent) -> io::Result<()> {
        match event {
            MailEvent::Unlocking => self.account_state = AccountState::Connecting,
            MailEvent::Connected => {
                // The connection that waits for new mail says itself when it works again.
                self.account_state = AccountState::Connected;
                (self.is_unlocking, self.failed_connections) = (false, 0);
                self.send_job(Job::ReadUnread);
                if self.is_open() {
                    self.refresh_if_stale();
                }
            }
            MailEvent::UnlockFailed(problem) => {
                if let Some(text) = self.handle_unlock_problem(problem) {
                    self.show_problem_notification(&text);
                }
            }
            MailEvent::NewMailDelayed(problem) => {
                self.new_mail_problem = problem;
                // If new mail comes again, the user can do everything else again too.
                if self.new_mail_problem.is_none() && self.unlocks_by_itself() {
                    self.unlock(false);
                }
            }
            MailEvent::MayConnectAgain => {
                if self.unlocks_by_itself() {
                    self.unlock(false);
                }
            }
            MailEvent::Folders(folders) => self.card.folders = folders,
            MailEvent::Unread { count, newest } => (self.unread_count, self.newest_unread) = (count, newest),
            MailEvent::List(request, page) if request == self.last_list_request => {
                self.card.is_loading = false;
                match page {
                    Ok(page) => self.add_page(page),
                    Err(e) => self.card.message = self.connection_problem_text(e),
                }
            }
            MailEvent::MailOpened(request, mail) if request == self.last_mail_request => {
                self.card.is_opening = false;
                match mail {
                    Ok(mail) => {
                        self.request_of_opened_mail = request;
                        self.show_opened_mail(bar, *mail)?;
                    }
                    Err(e) => self.card.message = self.connection_problem_text(e),
                }
            }
            MailEvent::Original(request, original) => self.handle_original(bar, request, original)?,
            MailEvent::Sent(request, result) => self.handle_sent(request, result),
            MailEvent::DraftSaved(id, result) => self.handle_draft_saved(&id, result),
            MailEvent::DraftOpened(request, saved_draft) if request == self.last_mail_request => {
                self.continue_draft(bar, saved_draft)?
            }
            MailEvent::Moved(target, result) => {
                self.show_removal(result, if target == MoveTarget::Archive { "archived" } else { "deleted" });
            }
            MailEvent::DeletedForGood(result) => self.show_removal(result, "deleted"),
            MailEvent::AttachmentSaved(result) => {
                self.card.message = match result {
                    Ok(path) => {
                        let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
                        self.texts.t("saved_to", &[("file", name.as_str().into())])
                    }
                    Err(e) => self.connection_problem_text(e),
                };
            }
            MailEvent::NewMail(mails) => {
                if self.card.list_query.folder == INBOX {
                    self.card.new_mail_count += mails.len();
                    // A screen reader may be reading the list aloud, so it doesn't change until the user asks
                    // for it.
                    if self.is_open() && !self.surroundings.screen_reader {
                        self.reload_list();
                    }
                }
                mails.into_iter().for_each(|mail| self.notify_new_mail(mail));
            }
            MailEvent::InboxChanged => {
                self.is_list_stale = true;
                self.send_job(Job::ReadUnread);
                if self.is_open() {
                    self.send_job(Job::ReadFolders);
                }
            }
            MailEvent::Problem(e) => {
                eprintln!("{e}");
                self.card.message = self.connection_problem_text(e);
            }
            MailEvent::List(..) | MailEvent::MailOpened(..) | MailEvent::DraftOpened(..) => {}
        }
        Ok(())
    }

    /// Takes the mail that the user answers or forwards.
    fn handle_original(
        &mut self,
        bar: &Bar,
        request: u64,
        original: Result<(String, u32, Box<OriginalMail>), ConnectionProblem>,
    ) -> io::Result<()> {
        let Some(purpose) = self.original_requests.remove(&request) else { return Ok(()) };
        let own_address = self.account.as_ref().map(Account::address).unwrap_or_default();
        let (folder, uid, original) = match original {
            Ok((folder, uid, original)) => (folder, uid, original),
            Err(e) => {
                let problem = self.connection_problem_text(e);
                if let OriginalPurpose::SendReply(mail, text) = purpose {
                    let draft = Draft::reply_without_original(&mail, &own_address, INBOX, text);
                    self.keep_failed_reply(draft, &problem);
                } else {
                    self.card.message = problem;
                }
                return Ok(());
            }
        };
        let kind = if let OriginalPurpose::WriteDraft(kind) = &purpose { *kind } else { DraftKind::Reply };
        let mut draft =
            Draft::from_original(kind, &original, &own_address, &self.texts, &self.date_time_format);
        draft.answered_mail = (kind != DraftKind::Forward).then_some((folder, uid));
        match purpose {
            OriginalPurpose::WriteDraft(_) => {
                self.start_or_continue_editor(draft);
                self.show_and_focus(bar)?;
            }
            OriginalPurpose::SendReply(mail, text) => {
                draft.body = format!("{}{}", text.trim(), draft.body);
                if !draft.goes_only_to(&mail.from) {
                    let text = self.texts.t("reply_waits", &[("people", draft.to.as_str().into())]);
                    self.keep_quick_reply(draft, text);
                    return Ok(());
                }
                let request = self.next_request();
                self.quick_replies.insert(request, draft.clone());
                self.send_job(Job::Send { request, draft: Box::new(draft), saved_ids: Vec::new() });
            }
        }
        Ok(())
    }

    /// Goes on with a saved draft.
    fn continue_draft(
        &mut self,
        bar: &Bar,
        saved_draft: Result<(Box<Draft>, String), ConnectionProblem>,
    ) -> io::Result<()> {
        match saved_draft {
            Ok((draft, id)) => {
                // If it is the one that the user is writing, what is there is newer.
                let is_same_draft = |editor: &DraftEditor| editor.saved_ids.contains(&id);
                if !self.card.editor.as_ref().is_some_and(is_same_draft) {
                    self.start_or_continue_editor(*draft);
                    if let Some(editor) = &mut self.card.editor
                        && draft::is_saved_by_pill(&id)
                    {
                        editor.saved_ids = vec![id];
                    }
                }
                self.show_and_focus(bar)?;
            }
            Err(e) => self.card.message = self.connection_problem_text(e),
        }
        Ok(())
    }

    fn add_page(&mut self, page: account_worker::Page) {
        let card = &mut self.card;
        if page.first_index == 0 {
            card.page = page;
        } else {
            // New mail may have pushed the others down, so that some of them are already in the list.
            let listed_uids: BTreeSet<_> = card.page.mails.iter().map(|mail| mail.uid).collect();
            card.page.total = page.total;
            card.page.mails.extend(page.mails.into_iter().filter(|mail| !listed_uids.contains(&mail.uid)));
        }
        if !card.page.mails.iter().any(|mail| mail.uid == card.selected_uid) {
            card.selected_uid = card.page.mails.first().map_or(0, |mail| mail.uid);
        }
    }

    fn show_opened_mail(&mut self, bar: &Bar, opened_mail: OpenedMail) -> io::Result<()> {
        if self.card.page.folder == opened_mail.folder
            && let Some(mail) = self.card.page.mails.iter_mut().find(|mail| mail.uid == opened_mail.uid)
        {
            mail.is_seen = true;
        }
        let is_trusted = self.trusted_senders.contains(&opened_mail.from.address.to_lowercase());
        self.card.opened_mail = Some(opened_mail);
        if is_trusted {
            self.fetch_web_pictures();
        }
        // The keyboard focus moves to the mail if that is what the user asked for.
        if self.is_open() && self.wants_focus_on_mail() {
            self.show_and_focus(bar)?;
        }
        Ok(())
    }

    fn connection_problem_text(&self, problem: ConnectionProblem) -> String {
        match problem {
            ConnectionProblem::Explained(key) => self.t(key),
            problem => problem.to_string(),
        }
    }

    fn problem_text(&self, problem: DraftProblem) -> String {
        match problem {
            DraftProblem::NoRecipient => self.t("no_recipient"),
            DraftProblem::TooBig => self.t("the_attachments_are_over_25_mb"),
            DraftProblem::UnreadableFile(name, e) => {
                let values = [("basename", name.as_str().into()), ("strerror", e.as_str().into())];
                self.texts.t("can_t_read", &values)
            }
            DraftProblem::Unwritable(e) => e,
            DraftProblem::Connection(e) => self.connection_problem_text(e),
        }
    }

    /// Tells the user how saving a draft went.
    fn handle_draft_saved(&mut self, id: &str, result: Result<(), DraftProblem>) {
        let problem = result.err().map(|problem| {
            let error = self.problem_text(problem);
            self.texts.t("draft_not_saved", &[("error", error.as_str().into())])
        });
        let mut is_wanted = false;
        let waiting_editors = self.waiting_editors.iter_mut().map(|(editor, _)| editor);
        for editor in self.card.editor.iter_mut().chain(&mut self.left_editors).chain(waiting_editors) {
            let Some(i) = editor.saved_ids.iter().position(|saved_id| saved_id == id) else { continue };
            is_wanted = true;
            // Otherwise a newer draft of the same mail is on its way.
            if i + 1 == editor.saved_ids.len() {
                editor.is_saving = false;
            }
            if problem.is_none() {
                editor.saved_ids.drain(..i);
            } else {
                // It is tried again the next time the card closes.
                editor.saved_draft = Draft::default();
            }
        }
        let is_done = |editor: &mut DraftEditor| !editor.is_saving && !editor.is_sending();
        let done_editors: Vec<_> = self.left_editors.extract_if(.., is_done).collect();
        match problem {
            // The user has thrown it away meanwhile.
            _ if !is_wanted => {}
            // The question when the card opens says enough.
            None if self.card.editor.as_ref().map_or(self.is_open(), |editor| !editor.asks_to_continue) => {
                self.card.message = self.t("saved_in_drafts")
            }
            None => {}
            Some(problem) => {
                // The user has left them, but they aren't lost: they are there again.
                self.waiting_editors.extend(done_editors.into_iter().map(|editor| (editor, problem.clone())));
                self.card.message = problem;
                self.show_waiting_editor();
            }
        }
        self.refresh_drafts();
    }

    /// Says what became of a mail that the user removed from a folder.
    fn show_removal(&mut self, result: Result<(), ConnectionProblem>, success_key: &str) {
        self.card.message = match result {
            Ok(()) => self.t(success_key),
            Err(e) => {
                // The mail is still there, so the list is read again.
                self.reload_list();
                self.connection_problem_text(e)
            }
        };
    }

    /// Reads the list and the folders again, now or when the card opens, since the drafts aren't the same.
    fn refresh_drafts(&mut self) {
        self.is_list_stale = true;
        if self.is_open() {
            self.send_job(Job::ReadFolders);
            let shown_folder = &self.card.list_query.folder;
            if self
                .card
                .folders
                .iter()
                .any(|folder| folder.name == *shown_folder && folder.role == FolderRole::Drafts)
            {
                self.reload_list();
            }
        }
    }

    fn handle_sent(&mut self, request: u64, result: Result<(), DraftProblem>) {
        let problem = result.err().map(|problem| self.problem_text(problem));
        if let Some(draft) = self.quick_replies.remove(&request) {
            if let Some(e) = problem {
                self.keep_failed_reply(draft, &e);
            }
            return;
        }
        // The user may have left the mail while it was being sent, and may be writing another.
        let is_sent_one = |editor: &mut DraftEditor| editor.send_request == Some(request);
        let is_in_card = self.card.editor.as_mut().is_some_and(is_sent_one);
        let editor = if is_in_card {
            self.card.editor.take()
        } else {
            self.left_editors.extract_if(.., is_sent_one).next()
        };
        let Some(mut editor) = editor else { return };
        editor.send_request = None;
        match problem {
            None => {
                if !editor.saved_ids.is_empty() {
                    self.refresh_drafts();
                }
                if is_in_card {
                    self.focus_on_mail_or_list();
                }
                self.card.message = self.t("sent");
                self.show_waiting_editor();
            }
            Some(problem) => {
                self.card.message.clone_from(&problem);
                if is_in_card {
                    self.card.editor = Some(editor);
                } else {
                    self.waiting_editors.push((editor, problem));
                    self.show_waiting_editor();
                }
                if !self.is_open() {
                    self.save_and_pause_editor();
                }
            }
        }
    }

    /// Shows a notification that stays until the user closes it.
    fn show_problem_notification(&self, text: &str) {
        // The tests must not show anything on the desktop that they run on.
        if !cfg!(test) {
            notification::show("mail-message-new", true, &self.t("mail"), text);
        }
    }

    /// Tells the user that a reply from a notification couldn't be sent.
    fn keep_failed_reply(&mut self, draft: Draft, problem: &str) {
        let text = self.texts.t("couldn_t_send_the_reply", &[("error", problem.into())]);
        self.keep_quick_reply(draft, text);
    }

    /// Keeps a reply from a notification in the card, so that the user can send it there. `text` tells them why.
    fn keep_quick_reply(&mut self, draft: Draft, text: String) {
        self.show_problem_notification(&text);
        self.waiting_editors.push((DraftEditor { draft, ..DraftEditor::default() }, text));
        self.show_waiting_editor();
        if !self.is_open() {
            self.save_and_pause_editor();
        }
    }

    /// Shows a notification about a new mail. The user can write a reply in it.
    fn notify_new_mail(&self, mail: MailSummary) {
        let title = mail.from.name_or_address().to_owned();
        let text = if mail.subject.is_empty() { self.t("no_subject") } else { mail.subject.clone() };
        let (app_name, open_text, reply_text) = (self.t("mail"), self.t("open"), self.t("reply"));
        let placeholder = self.texts.t("reply_to", &[("name", title.as_str().into())]);
        self.work.start_optional(move || {
            let notification = Notification {
                app_name: &app_name,
                icon: "mail-unread",
                desktop_entry: DESKTOP_ENTRY,
                category: "email.arrived",
                title: &title,
                text: &notification::escape_and_shorten(&text),
                click_text: &open_text,
                reply_text: &reply_text,
                placeholder: &placeholder,
            };
            let response = notifications::show_and_wait(&notification)
                .map_err(|e| eprintln!("a notification: {e}"))
                .ok()?;
            response.map(|response| WorkResult::NotificationUsed(Box::new(mail), response))
        });
    }

    fn send_views(&mut self, bar: &Bar) -> io::Result<()> {
        let address = self.account.as_ref().map(Account::address).unwrap_or_default();
        let view_data = ViewData {
            texts: &self.texts,
            date_time_format: &self.date_time_format,
            account_state: &self.account_state,
            new_mail_problem: self.new_mail_problem.as_deref(),
            address: &address,
            unread_count: self.unread_count,
            newest_unread: &self.newest_unread,
            card: &self.card,
            screen_rows: self.screen_rows,
        };
        let views = [
            (Part::Tab, view_data.tab()),
            (Part::Peek, view_data.peek()),
            (Part::Full, view_data.full_card()),
        ];
        for instance in self.instances.keys() {
            for (part, view) in &views {
                let key = (instance.clone(), *part);
                if self.sent_views.get(&key) != Some(view) {
                    let place = Place::for_instance(instance.clone());
                    bar.send(&FromPill::Show { place, part: *part, view: view.clone() })?;
                    self.sent_views.insert(key, view.clone());
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use account_worker::{Folder, Page};

    fn test_pill() -> (Bar, Pill) {
        let mut bar = Bar::stand_in();
        let pill = Pill::new(bar.waker().expect("a waker"));
        (bar, pill)
    }

    #[test]
    fn a_server_that_couldnt_be_reached_is_tried_again() {
        let (bar, mut pill) = test_pill();
        let mut wait_after = |problem| {
            pill.is_unlocking = true;
            assert_eq!(pill.next_wake(), None, "the answer hasn't come");
            pill.handle_mail_event(&bar, MailEvent::UnlockFailed(problem)).expect("handled");
            pill.next_wake().map(|wake_at| (wake_at - now()) as f64 / 60_000.0).map(f64::ceil)
        };
        let waits = [1, 2, 3, 4, 5].map(|_| wait_after(UnlockProblem::NoConnection("no route".into())));
        assert_eq!(waits, [1.0, 2.0, 4.0, 5.0, 5.0].map(Some), "minutes");
        let next_try_at = uptime_ms() + 7 * 60_000;
        let delayed = UnlockProblem::LoginDelayed { problem: "too busy".into(), next_try_at };
        assert_eq!(wait_after(delayed), Some(7.0), "the login has pauses of its own");
        let refused = UnlockProblem::LoginRefused("wrong password".into());
        assert_eq!(wait_after(refused), None, "the user has to do something about it");
    }

    #[test]
    fn a_clock_that_is_set_back_delays_no_new_try() {
        let (bar, mut pill) = test_pill();
        let no_connection = MailEvent::UnlockFailed(UnlockProblem::NoConnection("no route".into()));
        pill.handle_mail_event(&bar, no_connection).expect("handled");
        let ms_left = pill.next_unlock_at - uptime_ms();
        assert!((50_000..=60_000).contains(&ms_left), "it isn't counted with the time of day: {ms_left}");
    }

    fn in_english(pill: &mut Pill, bar: &Bar, runs_in_background: bool) {
        let (language, locale) = ("en".into(), "en_US".into());
        let surroundings = Surroundings { language, locale, runs_in_background, ..Default::default() };
        pill.send_hello(bar, surroundings).expect("sent");
        pill.instances.insert("mail".into(), Settings::default());
    }

    fn sent_view(pill: &mut Pill, bar: &Bar, part: Part) -> String {
        pill.send_views(bar).expect("sent");
        serde_json::to_string(&pill.sent_views[&("mail".to_owned(), part)]).expect("a view")
    }

    #[test]
    fn a_refused_login_is_told_once_and_shown_on_the_tab() {
        let (bar, mut pill) = test_pill();
        in_english(&mut pill, &bar, false);
        let refused = || UnlockProblem::LoginRefused("wrong password".into());
        pill.handle_mail_event(&bar, MailEvent::Connected).expect("handled");
        assert_eq!(pill.handle_unlock_problem(UnlockProblem::NoConnection("no route".into())), None);

        pill.handle_mail_event(&bar, MailEvent::Connected).expect("handled");
        let text = pill.handle_unlock_problem(refused()).expect("the user is told");
        assert!(text.contains("Unlock") && text.contains("wrong password"), "{text}");
        let tab = sent_view(&mut pill, &bar, Part::Tab);
        assert!(tab.contains("mailError") && tab.contains("warning"), "{tab}");
        assert!(tab.contains("Mail, wrong password") && tab.contains("\"unlock\""), "{tab}");
        assert_eq!(pill.handle_unlock_problem(refused()), None, "it is told only once");

        pill.handle_mail_event(&bar, MailEvent::Unlocking).expect("handled");
        assert_eq!(pill.handle_unlock_problem(refused()), None, "the user has asked and sees the answer");
    }

    #[test]
    fn a_background_service_tells_that_the_login_is_refused() {
        let (bar, mut pill) = test_pill();
        in_english(&mut pill, &bar, true);
        let refused = || UnlockProblem::LoginRefused("wrong password".into());
        let text = pill.handle_unlock_problem(refused()).expect("told already after the first login");
        assert!(text.contains(UNLOCK_COMMAND) && text.contains("wrong password"), "{text}");
        assert_eq!(pill.handle_unlock_problem(refused()), None, "it is told only once");
        pill.handle_mail_event(&bar, MailEvent::Unlocking).expect("handled");
        assert!(pill.handle_unlock_problem(refused()).is_some(), "there is no tab with the answer");
    }

    #[test]
    fn a_background_service_tells_that_the_password_command_failed() {
        for (runs_in_background, error, expected_end) in [
            (true, "no such entry", Some("to try again. no such entry")),
            (true, "", Some("to try again.")),
            (false, "no such entry", None),
        ] {
            let (bar, mut pill) = test_pill();
            in_english(&mut pill, &bar, runs_in_background);
            pill.handle_mail_event(&bar, MailEvent::Unlocking).expect("handled");
            let text = pill.handle_unlock_problem(UnlockProblem::Failed(error.into()));
            let is_right = match (&text, expected_end) {
                (Some(text), Some(end)) => text.contains(UNLOCK_COMMAND) && text.ends_with(end),
                (text, end) => text.is_none() && end.is_none(),
            };
            assert!(is_right, "{text:?}");
        }
    }

    #[test]
    fn the_tab_and_the_card_show_that_new_mail_doesnt_come() {
        let (bar, mut pill) = test_pill();
        in_english(&mut pill, &bar, false);
        pill.handle_mail_event(&bar, MailEvent::Connected).expect("handled");
        let shows_problem = |pill: &mut Pill| {
            [Part::Tab, Part::Peek, Part::Full].map(|part| sent_view(pill, &bar, part).contains("too busy"))
        };
        assert_eq!(shows_problem(&mut pill), [false; 3]);
        let delayed = MailEvent::NewMailDelayed(Some("too busy".into()));
        pill.handle_mail_event(&bar, delayed).expect("handled");
        assert_eq!(shows_problem(&mut pill), [true; 3]);
        assert!(sent_view(&mut pill, &bar, Part::Tab).contains("mailError"));
        let card = sent_view(&mut pill, &bar, Part::Full);
        assert!(card.contains("Try again") && card.contains("\"list\""), "mail can still be read: {card}");
        pill.handle_mail_event(&bar, MailEvent::Connected).expect("handled");
        assert_eq!(shows_problem(&mut pill), [true; 3], "only the other connection works again");
        pill.handle_mail_event(&bar, MailEvent::NewMailDelayed(None)).expect("handled");
        assert_eq!(shows_problem(&mut pill), [false; 3]);
    }

    #[test]
    fn a_pause_ends_when_the_network_is_back() {
        let (bar, mut pill) = test_pill();
        let (worker, jobs) = AccountWorker::stand_in();
        pill.account_worker = Some(worker);
        for (problem, expected_job_count) in [
            (UnlockProblem::NoConnection("no route".into()), 1),
            (UnlockProblem::LoginDelayed { problem: "busy".into(), next_try_at: i64::MAX }, 1),
            (UnlockProblem::LoginRefused("wrong password".into()), 0),
        ] {
            pill.handle_unlock_problem(problem);
            pill.handle_mail_event(&bar, MailEvent::MayConnectAgain).expect("handled");
            assert_eq!(jobs.try_iter().count(), expected_job_count);
        }
    }

    #[test]
    fn a_quick_reply_is_only_sent_to_whom_the_notification_shows() {
        let sent_and_kept = |reply_to: &str| {
            let (bar, mut pill) = test_pill();
            in_english(&mut pill, &bar, false);
            let (worker, jobs) = AccountWorker::stand_in();
            pill.account_worker = Some(worker);
            let headers = format!("From: Di <di@example.org>\r\n{reply_to}Subject: Hi\r\n\r\nHello");
            let (mail, _) = MailSummary::read_with_cc(7, &[], headers.as_bytes());
            pill.original_requests.insert(1, OriginalPurpose::SendReply(Box::new(mail), "On my way".into()));
            let original = OriginalMail::read(headers.as_bytes()).expect("a mail");
            let event = MailEvent::Original(1, Ok((INBOX.into(), 7, Box::new(original))));
            pill.handle_mail_event(&bar, event).expect("handled");
            let is_sent = jobs.try_iter().any(|job| matches!(job, Job::Send { .. }));
            let kept_draft = pill.card.editor.map(|editor| editor.draft);
            assert_eq!(kept_draft.is_some(), pill.card.message.contains("hasn't been sent"));
            (is_sent, kept_draft.is_some_and(|draft| draft.body.starts_with("On my way")))
        };
        let (sent, kept) = ((true, false), (false, true));
        assert_eq!(sent_and_kept(""), sent);
        assert_eq!(sent_and_kept("Reply-To: Di <DI@example.org>\r\n"), sent);
        assert_eq!(sent_and_kept("Reply-To: Di <help@example.org>\r\n"), kept, "the same name and domain");
        assert_eq!(sent_and_kept("Reply-To: di@example.net\r\n"), kept);
        assert_eq!(sent_and_kept("Reply-To: di@example.org, bo@example.org\r\n"), kept);
        assert_eq!(sent_and_kept("Reply-To: di@mail.example.org\r\n"), kept);
    }

    #[test]
    fn a_problem_is_explained_in_the_users_language() {
        let (bar, mut pill) = test_pill();
        let surroundings =
            Surroundings { language: "sv".into(), locale: "sv_SE".into(), ..Default::default() };
        pill.send_hello(&bar, surroundings).expect("sent");
        for key in ["no_trash_folder", "no_archive_folder", "the_message_is_gone", "waiting_for_the_keyring"]
        {
            let result = Err(ConnectionProblem::Explained(key));
            pill.handle_mail_event(&bar, MailEvent::Moved(MoveTarget::Archive, result)).expect("handled");
            assert!(pill.card.message.contains("inte") || pill.card.message.contains("låst"), "{key}");
        }
    }

    #[test]
    fn a_mail_in_the_trash_is_only_deleted_after_a_question() {
        let (bar, mut pill) = test_pill();
        let (worker, jobs) = AccountWorker::stand_in();
        pill.account_worker = Some(worker);
        let folder = |name: &str, role| Folder { name: name.into(), label: name.into(), role, unread: 0 };
        pill.card.folders = vec![folder(INBOX, FolderRole::Inbox), folder("Trash", FolderRole::Trash)];
        let mail = |uid| MailSummary { uid, subject: "Hello".into(), ..MailSummary::default() };
        pill.card.page =
            Page { folder: "Trash".into(), total: 2, first_index: 0, mails: vec![mail(1), mail(2)] };
        pill.card.selected_uid = 1;
        let place = Place::for_instance("mail");
        let mut use_action = |action: &str| {
            pill.handle_action(&bar, &place, action, None).expect("handled");
            (pill.card.delete_question.is_some(), pill.card.page.mails.len(), jobs.try_iter().count())
        };
        assert_eq!(use_action("delete"), (true, 2, 0), "the shortcut asks");
        assert_eq!(use_action("keepMail"), (false, 2, 0));
        assert_eq!(use_action("confirmDelete"), (false, 2, 0), "there is no question to answer");
        assert_eq!(use_action("deleteForGood"), (true, 2, 0), "the button asks");
        assert_eq!(use_action("confirmDelete"), (false, 1, 1));
    }

    #[test]
    fn the_question_about_deleting_keeps_its_mail() {
        let (bar, mut pill) = test_pill();
        let (worker, jobs) = AccountWorker::stand_in();
        pill.account_worker = Some(worker);
        let trash =
            Folder { name: "Trash".into(), label: "Trash".into(), role: FolderRole::Trash, unread: 0 };
        pill.card.folders = vec![trash];
        let mails = [1, 2].map(|uid| MailSummary { uid, ..MailSummary::default() }).to_vec();
        pill.card.page = Page { folder: "Trash".into(), total: 2, first_index: 0, mails };
        pill.card.selected_uid = 2;
        let place = Place::for_instance("mail");
        pill.run_shortcut(&bar, &place, "delete", Some("list")).expect("handled");
        pill.card.selected_uid = 1;
        for action in ["delete", "deleteForGood", "archive"] {
            pill.run_shortcut(&bar, &place, action, Some("list")).expect("handled");
            assert_eq!(pill.card.delete_question.as_ref().map(|question| question.uid), Some(2), "{action}");
        }
        assert_eq!((jobs.try_iter().count(), pill.card.page.mails.len()), (0, 2));
    }

    #[test]
    fn a_reply_in_a_notification_isnt_lost_if_it_cant_be_sent() {
        let (bar, mut pill) = test_pill();
        let headers = b"From: Di <di@example.org>\r\nReply-To: list@example.org\r\nSubject: Hi\r\n\
            Message-ID: <2@example.org>\r\nReferences: <1@example.org>\r\n\r\n";
        let (mail, _) = MailSummary::read_with_cc(7, &[], headers);
        pill.original_requests.insert(1, OriginalPurpose::SendReply(Box::new(mail), "On my way".into()));
        let problem = || ConnectionProblem::Lost("no route".into());
        pill.handle_mail_event(&bar, MailEvent::Original(1, Err(problem()))).expect("handled");
        let kept_draft = pill.card.editor.take().expect("it is in the card").draft;
        let expected_draft = Draft {
            to: "list@example.org".into(),
            subject: "Re: Hi".into(),
            body: "On my way".into(),
            in_reply_to: "2@example.org".into(),
            references: vec!["1@example.org".into(), "2@example.org".into()],
            answered_mail: Some((INBOX.into(), 7)),
            ..Draft::default()
        };
        assert_eq!(kept_draft, expected_draft);

        pill.quick_replies.insert(2, Draft { body: "Soon".into(), ..kept_draft });
        pill.handle_mail_event(&bar, MailEvent::Sent(2, Err(DraftProblem::Connection(problem()))))
            .expect("handled");
        assert_eq!(pill.card.editor.expect("it is in the card").draft.body, "Soon");
    }

    /// Returns a pill with an account whose card is open, and the jobs that it gives to its worker.
    fn writing_pill() -> (Bar, Pill, std::sync::mpsc::Receiver<Job>) {
        let (bar, mut pill) = test_pill();
        in_english(&mut pill, &bar, false);
        let (worker, jobs) = AccountWorker::stand_in();
        pill.account_worker = Some(worker);
        let server = account::Server {
            host: "mail.example.org".into(),
            port: 993,
            user: "ada".into(),
            starts_with_tls: true,
        };
        pill.account = Some(Account::made_up_account("ada@example.org", server.clone(), server));
        pill.account_state = AccountState::Connected;
        set_card_open(&mut pill, &bar, true);
        (bar, pill, jobs)
    }

    fn set_card_open(pill: &mut Pill, bar: &Bar, is_open: bool) {
        let place = Place::for_instance("mail");
        let message = if is_open {
            ToPill::Opened { place, part: Part::Full, rows: 40 }
        } else {
            ToPill::Closed { place, by_tab: false }
        };
        pill.handle_message(bar, message).expect("handled");
    }

    fn use_action(pill: &mut Pill, bar: &Bar, action: &str, text: &str) {
        let value = Some(ElementValue::Text(text.into()));
        pill.handle_action(bar, &Place::for_instance("mail"), action, value).expect("handled");
    }

    fn id_of_saved_draft(jobs: &std::sync::mpsc::Receiver<Job>) -> String {
        let saved_id = jobs.try_iter().find_map(|job| match job {
            Job::SaveDraft { id, .. } => Some(id),
            _ => None,
        });
        saved_id.expect("the draft is being saved")
    }

    #[test]
    fn a_draft_that_is_left_while_it_is_being_saved_comes_back_if_that_fails() {
        let (bar, mut pill, jobs) = writing_pill();
        use_action(&mut pill, &bar, "compose", "");
        use_action(&mut pill, &bar, "body", "A long letter");
        set_card_open(&mut pill, &bar, false);
        let saved_id = id_of_saved_draft(&jobs);
        set_card_open(&mut pill, &bar, true);
        use_action(&mut pill, &bar, "goOn", "");
        use_action(&mut pill, &bar, "cancel", "");
        assert!(pill.card.editor.is_none(), "nothing has changed, so there is no question");
        let problem = DraftProblem::Connection(ConnectionProblem::Lost("no route".into()));
        let event = MailEvent::DraftSaved(saved_id, Err(problem));
        pill.handle_mail_event(&bar, event).expect("handled");
        assert_eq!(pill.card.editor.expect("it is there again").draft.body, "A long letter");
    }

    fn choose_files(pill: &mut Pill, bar: &Bar, request: u64) {
        pill.attach_chosen_files(bar, request, vec!["map.png".into()]).expect("handled");
    }

    fn attached_file_count(pill: &Pill) -> Option<usize> {
        pill.card.editor.as_ref().map(|editor| editor.draft.attached_files.len())
    }

    #[test]
    fn files_can_be_chosen_before_anything_is_written() {
        let (bar, mut pill, _jobs) = writing_pill();
        use_action(&mut pill, &bar, "compose", "");
        let request = pill.start_file_request().expect("there is a mail");
        set_card_open(&mut pill, &bar, false);
        choose_files(&mut pill, &bar, request);
        assert_eq!(attached_file_count(&pill), Some(1));
        set_card_open(&mut pill, &bar, false);
        assert_eq!(attached_file_count(&pill), Some(1));

        use_action(&mut pill, &bar, "drop:0", "");
        set_card_open(&mut pill, &bar, false);
        assert_eq!(attached_file_count(&pill), None, "an empty mail isn't kept");
    }

    #[test]
    fn files_go_to_the_mail_that_they_were_chosen_for() {
        let (bar, mut pill, jobs) = writing_pill();
        use_action(&mut pill, &bar, "compose", "");
        use_action(&mut pill, &bar, "to", "bo@example.org");
        let request = pill.start_file_request().expect("there is a mail");
        set_card_open(&mut pill, &bar, false);
        let saved_id = id_of_saved_draft(&jobs);
        set_card_open(&mut pill, &bar, true);
        pill.start_or_continue_editor(Draft { to: "di@example.org".into(), ..Draft::default() });
        choose_files(&mut pill, &bar, request);
        assert_eq!(attached_file_count(&pill), Some(0), "the user is writing to Di now");
        let event = MailEvent::DraftSaved(saved_id, Ok(()));
        pill.handle_mail_event(&bar, event).expect("handled");

        use_action(&mut pill, &bar, "cancel", "");
        assert_eq!(attached_file_count(&pill), Some(1));
        let editor = pill.card.editor.expect("the first mail is there again");
        assert_eq!(editor.draft.to, "bo@example.org");
        assert!(!editor.is_saving && !editor.asks_to_continue);
    }

    #[test]
    fn a_draft_that_is_thrown_away_while_it_is_being_saved_isnt_called_saved() {
        let (bar, mut pill, jobs) = writing_pill();
        use_action(&mut pill, &bar, "compose", "");
        use_action(&mut pill, &bar, "body", "A long letter");
        set_card_open(&mut pill, &bar, false);
        let saved_id = id_of_saved_draft(&jobs);
        set_card_open(&mut pill, &bar, true);
        use_action(&mut pill, &bar, "discard", "");
        let message = pill.card.message.clone();
        let event = MailEvent::DraftSaved(saved_id, Ok(()));
        pill.handle_mail_event(&bar, event).expect("handled");
        assert_eq!(pill.card.message, message);
    }

    #[test]
    fn a_draft_that_is_opened_instead_of_a_mail_doesnt_leave_the_card_loading() {
        let (bar, mut pill, _jobs) = writing_pill();
        let drafts =
            Folder { name: "Drafts".into(), label: "Drafts".into(), role: FolderRole::Drafts, unread: 0 };
        pill.card.folders = vec![drafts];
        pill.card.page = Page { folder: "Drafts".into(), ..Page::default() };
        use_action(&mut pill, &bar, "openUnread:7", "");
        assert!(pill.card.is_opening);
        use_action(&mut pill, &bar, "open", "3");
        let mail_is_late = Err(ConnectionProblem::Explained("the_message_is_gone"));
        let request = pill.last_mail_request;
        pill.handle_mail_event(&bar, MailEvent::MailOpened(request - 1, mail_is_late)).expect("handled");
        let draft = Draft { to: "di@example.org".into(), ..Draft::default() };
        let event = MailEvent::DraftOpened(request, Ok((Box::new(draft), "made-up".into())));
        pill.handle_mail_event(&bar, event).expect("handled");
        use_action(&mut pill, &bar, "cancel", "");
        assert!(pill.card.editor.is_none() && !pill.card.is_opening);
    }
}
