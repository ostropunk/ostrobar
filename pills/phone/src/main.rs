//! Shows the phone, through KDE Connect. The tab has its battery. The card has what can be done with the
//! phone, and its SMS.

mod kde_connect;
mod setup;
mod share;
mod sms;
mod view;

use kde_connect::{Phone, PhoneRequest, read_phone, send_request};
use ostrobar_pill::setup::run_setup_if_asked;
use ostrobar_pill::{
    Bar, DateTimeFormat, Program, SentViews, Settings, Start, TemporaryFolder, Texts, Work, first_settings,
    launch, load_texts, notification, now, run, text_setting,
};
use ostrobar_protocol::{
    message::{ElementValue, FromPill, Parcel, ParcelState, Place, Surroundings, ToPill},
    view::Part,
};
use sms::{Message, Recipient};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    io,
    path::PathBuf,
    process::ExitCode,
};
use view::{CardPage, Draft, ViewData};

/// How often the phone's state is read while the pill can be seen, in milliseconds.
const VISIBLE_INTERVAL_MS: i64 = 20_000;
/// The same while the pill can't be seen, in milliseconds. It must still be read, so that other pills know
/// whether they can send something to the phone.
const HIDDEN_INTERVAL_MS: i64 = 300_000;
/// How long the phone gets to answer a search, in milliseconds.
const SEARCH_TIME_LIMIT_MS: i64 = 4_000;

/// The result of work that was done on another thread.
enum WorkResult {
    PhoneState(Phone),
    Conversations(Result<Vec<Message>, String>),
    /// The number is the reading's own, as in [`OpenConversation::last_reading`].
    Conversation(u64, Result<Vec<Message>, String>),
    /// Whether an SMS was sent. The draft is kept here, so that it can be restored if sending failed.
    MessageSent(Recipient, Draft, Result<(), String>),
    FilesChosen(Vec<PathBuf>),
    /// The phone was asked to do something. The text is the key of what to say if that went well.
    RequestSent(&'static str, Result<(), String>),
    /// KDE Connect was asked to send the files with these names.
    FilesSent(String, Result<(), String>),
    /// Something from another pill was sent on to the phone. The number is the request to answer.
    ParcelSent(u64, Parcel, Result<(), String>),
}

/// The conversation that is open.
#[derive(Default)]
struct OpenConversation {
    id: i64,
    names: String,
    messages: Vec<Message>,
    is_loading: bool,
    /// The number of the last reading of it. An earlier one may end later, and is then ignored.
    last_reading: u64,
}

struct Pill {
    surroundings: Surroundings,
    texts: Texts,
    instances: BTreeMap<String, Settings>,
    work: Work<WorkResult>,
    runtime_folder: TemporaryFolder,
    phone: Phone,
    is_reading_phone: bool,
    /// The bar has been told that other pills can send things to the phone.
    is_offered: bool,
    is_visible: bool,
    open_places: HashSet<Place>,
    /// When the phone's state is read next.
    next_read_at: i64,
    /// Until when the phone is searched for. None if it isn't.
    search_ends_at: Option<i64>,
    conversations: Vec<Message>,
    is_loading_conversations: bool,
    problem: Option<String>,
    open_conversation: Option<OpenConversation>,
    reading_count: u64,
    /// The conversation that the user was in before going back to the list.
    left_conversation: Option<i64>,
    /// The user is writing to a new number.
    is_new_message: bool,
    draft: Draft,
    /// Unfinished messages that aren't on the card now, by conversation. None is the message to a new number.
    other_drafts: HashMap<Option<i64>, Vec<Draft>>,
    /// What a screen reader will be told once the card has been shown, because the card itself doesn't say it.
    announcements: Vec<String>,
    sent_views: SentViews,
}

fn main() -> ExitCode {
    run_setup_if_asked(&setup::SETUP_STEPS).unwrap_or_else(run::<Pill>)
}

impl Program for Pill {
    fn start(bar: &Bar, start: Start) -> io::Result<Self> {
        let mut pill = Self::new(start);
        pill.send_hello(bar)?;
        pill.read_phone();
        Ok(pill)
    }

    fn handle_message(&mut self, bar: &Bar, message: ToPill) -> io::Result<()> {
        match message {
            ToPill::Settings { instances } => {
                self.sent_views.retain_instances(&instances);
                self.instances = instances;
                self.read_phone();
            }
            ToPill::Surroundings { surroundings } => {
                self.texts = load_texts(&surroundings);
                self.surroundings = surroundings;
                self.send_hello(bar)?;
            }
            ToPill::Visible { visible, .. } => {
                self.is_visible = visible;
                if visible {
                    self.read_phone();
                }
            }
            ToPill::Opened { place, .. } => {
                let is_first_card = self.open_places.is_empty();
                self.open_places.insert(place);
                if is_first_card {
                    if !self.phone.is_reachable && !self.phone.id.is_empty() {
                        self.search_for_phone();
                    } else {
                        self.read_phone();
                    }
                    self.load_conversations();
                }
            }
            ToPill::Closed { place, .. } => {
                self.open_places.remove(&place);
                if self.open_places.is_empty() {
                    self.leave_conversation();
                    self.left_conversation = None;
                    self.conversations.clear();
                }
            }
            ToPill::Action { place, action, value } => self.handle_action(bar, &place, &action, value)?,
            ToPill::Call { request, command, .. } => match command.as_str() {
                "ring" => {
                    self.send_request(PhoneRequest::Ring);
                    bar.reply(request, true, "")?;
                }
                "status" => {
                    bar.reply(request, true, self.status_text())?;
                    self.read_phone();
                }
                _ => bar.reply(request, false, "")?,
            },
            ToPill::Parcel { request, parcel, .. } => {
                let phone_request =
                    share::phone_request(&parcel, &self.runtime_folder).filter(|_| self.phone.is_reachable);
                if let Some(phone_request) = phone_request {
                    let phone_id = self.phone.id.clone();
                    self.work.start(move || {
                        WorkResult::ParcelSent(request, parcel, send_request(&phone_id, &phone_request))
                    });
                } else {
                    bar.send(&FromPill::Receipt { request, info: None, reason: String::new() })?;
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
        while let Some(result) = self.work.take_result() {
            self.handle_result(bar, result)?;
        }
        let now = now();
        if self.search_ends_at.is_some_and(|ends_at| ends_at <= now) {
            self.search_ends_at = None;
            self.read_phone();
        }
        if self.next_read_at <= now {
            self.read_phone();
        }
        self.send_views(bar)?;
        self.send_announcements(bar)
    }

    fn next_wake(&self) -> Option<i64> {
        Some(self.search_ends_at.unwrap_or(i64::MAX).min(self.next_read_at))
    }
}

impl Pill {
    fn new(Start { instances, surroundings, waker, .. }: Start) -> Self {
        Self {
            texts: load_texts(&surroundings),
            surroundings,
            instances,
            work: Work::new(waker),
            runtime_folder: TemporaryFolder::new("phone"),
            phone: Phone::default(),
            is_reading_phone: false,
            is_offered: false,
            is_visible: false,
            open_places: HashSet::new(),
            next_read_at: 0,
            search_ends_at: None,
            conversations: Vec::new(),
            is_loading_conversations: false,
            problem: None,
            open_conversation: None,
            reading_count: 0,
            left_conversation: None,
            is_new_message: false,
            draft: Draft::default(),
            other_drafts: HashMap::new(),
            announcements: Vec::new(),
            sent_views: SentViews::default(),
        }
    }

    fn handle_action(
        &mut self,
        bar: &Bar,
        place: &Place,
        action: &str,
        value: Option<ElementValue>,
    ) -> io::Result<()> {
        let typed = if let Some(ElementValue::Text(text)) = value { text } else { String::new() };
        match action {
            "ring" => self.send_request(PhoneRequest::Ring),
            "clipboard" => self.send_request(PhoneRequest::Clipboard),
            "search" => self.search_for_phone(),
            "app" => {
                launch(&["kdeconnect-app"]);
                bar.close_card_for_window(place)?;
            }
            "files" => {
                let title = self.texts.t("send_to_the_phone", &[]);
                self.work.start(move || WorkResult::FilesChosen(ostrobar_bus::files::choose(&title)));
                bar.close_card_for_window(place)?;
            }
            "new" => {
                self.leave_conversation();
                self.is_new_message = true;
                self.open_draft(None);
                return self.open_card_for_writing(bar, place);
            }
            "back" => self.leave_conversation(),
            // The bar itself shows what is typed, so it is only stored here.
            "text" => self.draft.text = typed,
            "number" => self.draft.number = typed,
            "send" => {
                self.send_message();
                if self.open_conversation.is_some() {
                    return self.open_card_for_writing(bar, place);
                }
            }
            _ => {
                let id = action.strip_prefix("conversation:").and_then(|id| id.parse::<i64>().ok());
                let Some(newest_message) =
                    id.and_then(|id| self.conversations.iter().find(|message| message.conversation_id == id))
                else {
                    return Ok(());
                };
                let (id, names) = (newest_message.conversation_id, newest_message.names.join(", "));
                // The card may not have been drawn again since another conversation was opened.
                self.leave_conversation();
                self.open_conversation = Some(OpenConversation { id, names, ..OpenConversation::default() });
                self.open_draft(Some(id));
                self.load_conversation();
                return self.open_card_for_writing(bar, place);
            }
        }
        Ok(())
    }

    /// Shows the card with the keyboard focus in the field where the user writes.
    fn open_card_for_writing(&mut self, bar: &Bar, place: &Place) -> io::Result<()> {
        self.send_views(bar)?;
        bar.open_card(place.clone(), Part::Full)
    }

    /// Tells the bar about the commands, and about what other pills can send. They can only send something
    /// while the phone can be reached.
    fn send_hello(&mut self, bar: &Bar) -> io::Result<()> {
        self.is_offered = self.phone.is_reachable;
        let receivers = self.is_offered.then(|| share::receiver(self.texts.t("phone", &[])));
        bar.send_hello(&["ring", "status"], receivers.into_iter().collect())
    }

    /// The answer to the command `ostrobar phone status`.
    fn status_text(&self) -> String {
        let phone = &self.phone;
        if phone.id.is_empty() {
            return "no phone".into();
        }
        let battery = phone.battery.map(|battery| format!(", {battery}%")).unwrap_or_default();
        let charging = if phone.is_charging { " charging" } else { "" };
        format!(
            "{}: {}{battery}{charging}",
            phone.name,
            if phone.is_reachable { "reachable" } else { "away" }
        )
    }

    fn read_phone(&mut self) {
        self.next_read_at = now() + if self.is_visible { VISIBLE_INTERVAL_MS } else { HIDDEN_INTERVAL_MS };
        if self.is_reading_phone {
            return;
        }
        self.is_reading_phone = true;
        // There is only one phone, so the first entry decides which it is.
        let wanted_id = text_setting(first_settings(&self.instances), "device").to_owned();
        self.work.start(move || WorkResult::PhoneState(read_phone(&wanted_id)));
    }

    fn search_for_phone(&mut self) {
        self.search_ends_at = Some(now() + SEARCH_TIME_LIMIT_MS);
        std::thread::spawn(|| kde_connect::search_for_devices().map_err(|e| eprintln!("searching: {e}")));
    }

    fn send_request(&self, request: PhoneRequest) {
        let phone_id = self.phone.id.clone();
        if phone_id.is_empty() {
            return;
        }
        let success_key =
            if request == PhoneRequest::Ring { "the_phone_is_ringing" } else { "sent_to_the_phone" };
        self.work.start(move || WorkResult::RequestSent(success_key, send_request(&phone_id, &request)));
    }

    fn send_files(&mut self, files: &[PathBuf]) {
        let phone_id = self.phone.id.clone();
        let names = files.iter().filter_map(|file| file.file_name());
        let names = names.map(|name| name.to_string_lossy()).collect::<Vec<_>>().join(", ");
        let request = kde_connect::files_request(files);
        self.work.start(move || WorkResult::FilesSent(names, send_request(&phone_id, &request)));
    }

    /// Tells a screen reader the news, where the card is open.
    fn send_announcements(&mut self, bar: &Bar) -> io::Result<()> {
        for text in std::mem::take(&mut self.announcements) {
            for place in &self.open_places {
                bar.send(&FromPill::Announce { place: place.clone(), text: text.clone() })?;
            }
        }
        Ok(())
    }

    fn handle_result(&mut self, bar: &Bar, result: WorkResult) -> io::Result<()> {
        match result {
            WorkResult::PhoneState(phone) => {
                self.is_reading_phone = false;
                let is_newly_reachable = phone.is_reachable && !self.phone.is_reachable;
                self.phone = phone;
                if self.phone.is_reachable != self.is_offered {
                    self.send_hello(bar)?;
                }
                if is_newly_reachable {
                    self.search_ends_at = None;
                    self.announcements.push(format!(
                        "{}, {}",
                        self.phone.name,
                        self.texts.t("reachable", &[])
                    ));
                    if !self.open_places.is_empty() {
                        self.load_conversations();
                    }
                }
            }
            WorkResult::Conversations(conversations) => {
                self.is_loading_conversations = false;
                // No messages are kept after the card is closed.
                if !self.open_places.is_empty() {
                    match conversations {
                        Ok(conversations) => (self.conversations, self.problem) = (conversations, None),
                        Err(e) => self.problem = Some(e),
                    }
                }
            }
            WorkResult::Conversation(reading, messages) => {
                let Some(conversation) = self
                    .open_conversation
                    .as_mut()
                    .filter(|conversation| conversation.last_reading == reading)
                else {
                    return Ok(());
                };
                conversation.is_loading = false;
                match messages {
                    Ok(messages) => conversation.messages = messages,
                    Err(e) => eprintln!("a conversation: {e}"),
                }
            }
            WorkResult::MessageSent(_, _, Ok(())) => {
                self.load_conversation();
                self.load_conversations();
            }
            WorkResult::MessageSent(recipient, draft, Err(e)) => {
                self.handle_unsent_message(recipient, draft, &e)
            }
            WorkResult::RequestSent(success_key, outcome) => {
                let outcome = outcome.inspect_err(|e| eprintln!("the phone: {e}"));
                self.announcements
                    .push(self.texts.t(if outcome.is_ok() { success_key } else { "that_didn_t_work" }, &[]));
            }
            WorkResult::FilesChosen(files) if files.is_empty() => {}
            WorkResult::FilesChosen(files) => self.send_files(&files),
            // The card closed when the files were chosen, so a notification says how it went. KDE Connect sends
            // the files by itself after this, and doesn't say when they have arrived.
            WorkResult::FilesSent(names, Ok(())) => {
                notification::show("phone", false, &self.texts.t("sending_to_the_phone", &[]), &names);
            }
            WorkResult::FilesSent(_, Err(e)) => {
                eprintln!("the phone: {e}");
                let title = self.texts.t("the_files_weren_t_sent", &[]);
                notification::show("phone", false, &title, &self.texts.t("that_didn_t_work", &[]));
            }
            WorkResult::ParcelSent(request, parcel, outcome) => {
                let (info, problem) = match outcome {
                    Ok(()) => (Some(self.texts.t("sent_to_the_phone", &[])), String::new()),
                    Err(problem) => (None, problem),
                };
                // A notification, such as an alarm, is seen on the phone itself, so it isn't confirmed here.
                if let Some(title) = info.as_ref().filter(|_| parcel.kind != "notification") {
                    let text = if parcel.label.is_empty() { &parcel.data } else { &parcel.label };
                    notification::show("phone", false, title, text);
                }
                bar.send(&FromPill::Receipt { request, info, reason: problem })?;
            }
        }
        Ok(())
    }

    fn load_conversations(&mut self) {
        if self.is_loading_conversations || !self.phone.is_reachable || self.open_places.is_empty() {
            return;
        }
        self.is_loading_conversations = true;
        let phone_id = self.phone.id.clone();
        self.work.start(move || WorkResult::Conversations(sms::read_conversations(&phone_id)));
    }

    fn load_conversation(&mut self) {
        let Some(conversation) = self.open_conversation.as_mut().filter(|_| !self.phone.id.is_empty()) else {
            return;
        };
        self.reading_count += 1;
        (conversation.is_loading, conversation.last_reading) = (true, self.reading_count);
        let (phone_id, id, reading) = (self.phone.id.clone(), conversation.id, self.reading_count);
        self.work.start(move || WorkResult::Conversation(reading, sms::read_conversation(&phone_id, id)));
    }

    /// Returns the conversation that the user is writing in. Returns None if the message is to a new number.
    fn conversation_id(&self) -> Option<i64> {
        self.open_conversation.as_ref().map(|conversation| conversation.id)
    }

    /// Prepares new fields for a conversation or a new number, with the message that was begun there earlier.
    fn open_draft(&mut self, conversation_id: Option<i64>) {
        let draft_number = self.draft.draft_number + 1;
        let saved_draft = self.other_drafts.get_mut(&conversation_id).and_then(Vec::pop).unwrap_or_default();
        self.draft = Draft {
            initial_texts: (saved_draft.number.clone(), saved_draft.text.clone()),
            draft_number,
            ..saved_draft
        };
    }

    /// Goes back to the list. A message that was begun is kept for later.
    fn leave_conversation(&mut self) {
        if self.open_conversation.is_some() || self.is_new_message {
            if !self.draft.is_empty() {
                self.other_drafts.entry(self.conversation_id()).or_default().push(self.draft.clone());
            }
            (self.left_conversation, self.open_conversation, self.is_new_message) =
                (self.conversation_id(), None, false);
        }
    }

    fn send_message(&mut self) {
        let Some((recipient, draft)) = self.take_message_to_send() else { return };
        let phone_id = self.phone.id.clone();
        self.work.start(move || {
            let outcome = sms::send_message(&phone_id, &recipient, &draft.text);
            WorkResult::MessageSent(recipient, draft, outcome)
        });
    }

    /// Returns what the user has written, if it can be sent, and to whom. The card is then ready for something else.
    fn take_message_to_send(&mut self) -> Option<(Recipient, Draft)> {
        let recipient = match &self.open_conversation {
            Some(conversation) => Recipient::Conversation(conversation.id),
            None => Recipient::Number(self.draft.number.clone()),
        };
        let conversation_id = self.conversation_id();
        // If the user presses the button twice, the message to a new number has already been sent.
        let has_recipient =
            conversation_id.is_some() || self.is_new_message && !self.draft.number.trim().is_empty();
        if self.draft.text.trim().is_empty() || !has_recipient {
            return None;
        }
        let draft = self.draft.clone();
        if conversation_id.is_some() {
            // The fields are emptied for the next message.
            self.open_draft(conversation_id);
        } else {
            self.is_new_message = false;
        }
        Some((recipient, draft))
    }

    /// Tells the user that the message wasn't sent, and puts it back in its field. If the user has begun
    /// another message there, that one stays, and this one comes back after it.
    fn handle_unsent_message(&mut self, recipient: Recipient, draft: Draft, error: &str) {
        let (conversation_id, recipient_name) = match recipient {
            Recipient::Conversation(id) => {
                let newest_message = self.conversations.iter().find(|message| message.conversation_id == id);
                (Some(id), newest_message.map(|message| message.names.join(", ")).unwrap_or_default())
            }
            Recipient::Number(number) => (None, number),
        };
        let title = self.texts.t("the_message_wasn_t_sent", &[]);
        let values = [("who", recipient_name.as_str().into()), ("error", error.into())];
        notification::show("phone", false, &title, &self.texts.t("not_sent_kept", &values));
        let is_open = conversation_id.is_some() && self.conversation_id() == conversation_id
            || conversation_id.is_none() && self.is_new_message;
        // The last one is the first to be shown.
        self.other_drafts.entry(conversation_id).or_default().insert(0, draft);
        if is_open && self.draft.is_empty() {
            self.open_draft(conversation_id);
        }
    }

    fn send_views(&mut self, bar: &Bar) -> io::Result<()> {
        for (instance, settings) in &self.instances {
            let date_time_format = DateTimeFormat::new(&self.surroundings, settings);
            let page = match &self.open_conversation {
                Some(conversation) => CardPage::Conversation {
                    names: &conversation.names,
                    messages: &conversation.messages,
                    is_loading: conversation.is_loading,
                    draft: &self.draft,
                },
                None if self.is_new_message => CardPage::NewMessage { draft: &self.draft },
                None => CardPage::Conversations {
                    conversations: &self.conversations,
                    is_loading: self.is_loading_conversations,
                    problem: self.problem.as_deref(),
                    left_conversation: self.left_conversation,
                },
            };
            let (phone, is_searching) = (&self.phone, self.search_ends_at.is_some());
            let view_data = ViewData {
                texts: &self.texts,
                date_time_format: &date_time_format,
                phone,
                is_searching,
                page,
            };
            let views = [(Part::Tab, view_data.tab()), (Part::Peek, view_data.card())];
            self.sent_views.show(bar, &Place::for_instance(instance.clone()), views)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Returns a pill that hasn't asked for the real phone.
    fn test_pill() -> (Bar, Pill) {
        let mut bar = Bar::stand_in();
        let start = Start::for_test(&mut bar, "phone", serde_json::json!({})).expect("a start");
        (bar, Pill::new(start))
    }

    fn test_message(conversation_id: i64, body: &str) -> Message {
        let mut message = Message::default();
        (message.conversation_id, message.body) = (conversation_id, body.into());
        message
    }

    fn use_action(pill: &mut Pill, bar: &Bar, action: &str, text: &str) {
        let value = Some(ElementValue::Text(text.into()));
        pill.handle_action(bar, &Place::for_instance("phone"), action, value).expect("handled");
    }

    #[test]
    fn a_message_to_a_new_number_is_sent_once() {
        let (bar, mut pill) = test_pill();
        use_action(&mut pill, &bar, "new", "");
        use_action(&mut pill, &bar, "number", "+46700000000");
        use_action(&mut pill, &bar, "text", "On my way");
        let (_, sent_draft) = pill.take_message_to_send().expect("a message");
        assert_eq!(sent_draft.text, "On my way");
        assert!(pill.take_message_to_send().is_none(), "the user pressed the button twice");
        use_action(&mut pill, &bar, "new", "");
        assert!(pill.draft.is_empty());
    }

    #[test]
    fn a_message_that_was_begun_is_kept_when_two_conversations_are_pressed() {
        let (bar, mut pill) = test_pill();
        pill.conversations = vec![test_message(1, "Hi"), test_message(2, "Hi")];
        use_action(&mut pill, &bar, "conversation:1", "");
        use_action(&mut pill, &bar, "text", "On my way");
        for next_page in ["conversation:2", "new"] {
            use_action(&mut pill, &bar, next_page, "");
            assert!(pill.draft.is_empty());
            use_action(&mut pill, &bar, "conversation:1", "");
            assert_eq!(pill.draft.text, "On my way", "{next_page}");
        }
    }

    #[test]
    fn an_older_reading_of_a_conversation_doesnt_replace_a_newer() {
        let (bar, mut pill) = test_pill();
        pill.open_conversation =
            Some(OpenConversation { id: 1, last_reading: 2, ..OpenConversation::default() });
        let mut finish_reading = |number, body: &str| {
            let messages = vec![test_message(1, body)];
            pill.handle_result(&bar, WorkResult::Conversation(number, Ok(messages))).expect("handled");
            let conversation = pill.open_conversation.as_ref().expect("a conversation");
            conversation.messages.first().map(|message| message.body.clone())
        };
        assert_eq!(finish_reading(2, "The newest"), Some("The newest".into()));
        assert_eq!(finish_reading(1, "The oldest"), Some("The newest".into()));
    }
}
