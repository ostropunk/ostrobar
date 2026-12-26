//! What the pill shows: the envelope on the bar, the peek with the newest unread mails, and the full card.
//! The full card has the folders, a list, and a mail or a draft.

use crate::{
    account_worker::{Filter, Folder, FolderRole, ListQuery, Page},
    draft::Draft,
    html::{self, TextPiece},
    model::{MailPicture, MailSummary, OpenedMail, Person, format_people},
};
use ostrobar_pill::{
    DateTimeFormat, Texts,
    elements::{
        TextField, bold_text, button, chip, column, column_aligned, glyph, line, line_aligned, main_button,
        scrollable, small_wrapped_text, text,
    },
};
use ostrobar_protocol::{
    look::{Align, CardWidth, Color, TextSize},
    node::{ChoiceItem, Kind, Node, TextRun},
    view::{Style, View},
};

/// The most rows of text in the full card, unless it fills the screen.
const MAX_CARD_ROWS: u16 = 28;
/// The fewest rows of text for the full card, and for a text in it.
const MIN_ROWS: u16 = 8;
/// The rows above the list and the mail.
const TOP_ROWS: u16 = 2;
/// The rows that explain why new mail doesn't come.
const PROBLEM_ROWS: u16 = 2;
/// The rows of the question before a mail is deleted for good.
const DELETE_QUESTION_ROWS: u16 = 5;
/// The rows above the mail's text.
const MAIL_HEAD_ROWS: u16 = 9;
/// The rows around a draft's text.
const ROWS_AROUND_DRAFT: u16 = 12;
/// The most paragraphs that are shown separately, because a view can only have a limited number of elements.
/// If there are more, several are shown as one.
const MAX_PARAGRAPHS: usize = 300;

/// How far the pill has come with the account.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AccountState {
    /// There is no account.
    NoAccount,
    /// The keyring is locked, or the password isn't in it.
    Locked,
    Connecting,
    /// The server couldn't be reached, so the pill tries again after a while. The text says why.
    NoConnection(String),
    /// The server doesn't let the pill in just now, so the pill tries again after a while. The text says why.
    LoginDelayed(String),
    /// The password command failed, or the server refused. Nothing is tried again until the user asks for it.
    Failed(String),
    Connected,
}

/// A mail that the user is writing.
#[derive(Debug, Clone, Default)]
pub struct DraftEditor {
    pub draft: Draft,
    /// The draft as it was when its fields were created, or when the pill last changed them. The bar itself
    /// keeps what the user types after that.
    pub shown_draft: Draft,
    /// The number of the draft. It is part of the ids of the fields, so that a new draft gets new fields.
    pub field_version: u32,
    pub shows_cc: bool,
    /// The number of the request to send the mail, while it is being sent.
    pub send_request: Option<u64>,
    /// The draft is being saved.
    pub is_saving: bool,
    /// Suggestions for the name that the user is typing. They belong to Cc if `is_suggesting_cc` is true, and otherwise
    /// to To.
    pub suggestions: Vec<Person>,
    pub is_suggesting_cc: bool,
    /// The user has tried to send the mail without a subject, and has been asked for one. The next time, the
    /// mail is sent without it.
    pub has_asked_for_subject: bool,
    /// The ids of the drafts of this mail that are saved on the server. There is more than one only until the
    /// server has answered.
    pub saved_ids: Vec<String>,
    /// The draft as it was when it was last saved, or when the user started on it.
    pub saved_draft: Draft,
    /// Set while the user is asked whether to save the mail before leaving it. It is true if the answer is
    /// used from now on, without asking.
    pub save_question: Option<bool>,
    /// The card has closed since the user wrote this, so the next time it opens, the user is asked what to do
    /// with it.
    pub asks_to_continue: bool,
    /// The numbers of the requests for files to attach, while the user chooses them.
    pub file_requests: Vec<u64>,
}

impl DraftEditor {
    /// Whether nothing is lost if the mail is thrown away.
    pub fn is_unused(&self) -> bool {
        self.draft.is_empty() && self.file_requests.is_empty()
    }

    pub fn is_sending(&self) -> bool {
        self.send_request.is_some()
    }
}

/// What to do with a mail that the user leaves without sending it. These are the values of the setting.
pub const SAVE: &str = "save";
pub const DISCARD: &str = "dontSave";

/// A mail in the trash that the user is asked about before it is deleted for good.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeleteQuestion {
    pub folder: String,
    pub uid: u32,
    pub subject: String,
}

/// The state of the full card.
#[derive(Debug, Default)]
pub struct CardState {
    pub folders: Vec<Folder>,
    pub list_query: ListQuery,
    pub page: Page,
    pub is_loading: bool,
    /// A number that goes up for each draft, and when the user chooses a folder. It is part of the search
    /// field's id, and a new id gives a new field.
    pub field_version: u32,
    /// The number of the mail that is chosen in the list, or 0.
    pub selected_uid: u32,
    pub opened_mail: Option<OpenedMail>,
    pub is_opening: bool,
    pub editor: Option<DraftEditor>,
    pub delete_question: Option<DeleteQuestion>,
    /// The card fills the whole screen.
    pub is_full_screen: bool,
    /// A message to the user about what went wrong or what was done.
    pub message: String,
    /// The number of new mails that aren't in the list yet. The list doesn't change by itself.
    pub new_mail_count: usize,
    /// The id of the element that gets the keyboard focus first.
    pub focus_id: Option<String>,
}

pub struct ViewData<'a> {
    pub texts: &'a Texts,
    pub date_time_format: &'a DateTimeFormat,
    pub account_state: &'a AccountState,
    /// Why new mail doesn't come although the pill is connected, or None if it comes.
    pub new_mail_problem: Option<&'a str>,
    pub address: &'a str,
    pub unread_count: usize,
    pub newest_unread: &'a [MailSummary],
    pub card: &'a CardState,
    /// How many rows of text there is space for on the screen.
    pub screen_rows: u16,
}

impl ViewData<'_> {
    fn t(&self, key: &str) -> String {
        self.texts.t(key, &[])
    }

    fn text_with(&self, key: &str, name: &str, value: &str) -> String {
        self.texts.t(key, &[(name, value.into())])
    }

    pub fn tab(&self) -> View {
        let mail_text = self.t("mail");
        let (icon, color, spoken) = match self.account_state {
            AccountState::Connected if self.new_mail_problem.is_some() => {
                ("mailError", "warning", format!("{mail_text}, {}", self.problem_text()))
            }
            AccountState::Connected if self.unread_count > 0 => {
                let unread_text = self.unread_count.to_string();
                (
                    "mailUnread",
                    "text",
                    format!("{mail_text}, {}", self.text_with("unread", "unread", &unread_text)),
                )
            }
            AccountState::Connected => ("mail", "textDim", mail_text),
            AccountState::Connecting => {
                ("mail", "textFaint", format!("{mail_text}, {}", self.t("connecting")))
            }
            AccountState::NoAccount
            | AccountState::NoConnection(_)
            | AccountState::LoginDelayed(_)
            | AccountState::Failed(_) => {
                ("mailError", "warning", format!("{mail_text}, {}", self.problem_text()))
            }
            AccountState::Locked => {
                ("mailLocked", "textDim", format!("{mail_text}, {}", self.problem_text()))
            }
        };
        let mut parts = vec![glyph(icon, TextSize::Body, color)];
        if *self.account_state == AccountState::Connected && self.unread_count > 0 {
            parts.push(text(self.unread_count.to_string(), TextSize::Body, "text"));
        }
        let mut root = line(1.0, parts);
        if matches!(self.account_state, AccountState::Locked | AccountState::Failed(_)) {
            let press = Kind::Press { action: "unlock".into(), aside: None, child: Box::new(root) };
            root = Node::from(press).id("unlock").spoken(spoken.clone());
        }
        View { root, title: spoken, width: CardWidth::M, style: Style::Card, focus: None }
    }

    /// Explains why no mail can be shown, or why new mail doesn't come.
    fn problem_text(&self) -> String {
        match self.account_state {
            AccountState::NoAccount => self.t("no_account"),
            AccountState::Locked => self.t("waiting_for_the_keyring"),
            AccountState::NoConnection(problem) => self.text_with("no_connection", "error", problem),
            AccountState::LoginDelayed(problem) => self.text_with("new_mail_delayed", "error", problem),
            AccountState::Failed(problem) if problem.is_empty() => self.t("password_command_failed"),
            AccountState::Failed(problem) => problem.clone(),
            AccountState::Connecting | AccountState::Connected => match self.new_mail_problem {
                Some(problem) => self.text_with("new_mail_delayed", "error", problem),
                None => self.t("connecting"),
            },
        }
    }

    pub fn peek(&self) -> View {
        let mut nodes = Vec::new();
        if *self.account_state != AccountState::Connected || self.new_mail_problem.is_some() {
            nodes.push(small_wrapped_text(self.problem_text(), "textSoft"));
        } else if self.newest_unread.is_empty() {
            nodes.push(text(self.t("no_unread_mail"), TextSize::Small, "textFaint"));
        }
        nodes.extend(self.newest_unread.iter().map(|mail| {
            let (sender, arrival_time, subject) = (
                mail.from.name_or_address(),
                self.date_time_format.received_time(mail.sent_at),
                self.subject_text(&mail.subject),
            );
            let top_parts = vec![
                bold_text(sender, TextSize::Body, "text").grow(),
                text(&arrival_time, TextSize::Small, "textFaint"),
            ];
            let text_lines =
                column(0.0, vec![line(1.0, top_parts), text(&subject, TextSize::Small, "textDim")]);
            let child =
                Kind::Frame { color: Some(Color::theme("clear")), padding: 1.0, child: Box::new(text_lines) };
            let action = format!("openUnread:{}", mail.uid);
            Node::from(Kind::Press { action: action.clone(), aside: None, child: Box::new(child.into()) })
                .id(action)
                .spoken([sender, &subject, &arrival_time].join(", "))
        }));
        if self.unread_count > self.newest_unread.len() && *self.account_state == AccountState::Connected {
            let hidden_count = self.unread_count - self.newest_unread.len();
            nodes.push(text(
                count_text(self.texts, "more_click_the_envelope", hidden_count),
                TextSize::Small,
                "textFaint",
            ));
        }
        View {
            root: column(1.0, nodes),
            title: self.t("mail"),
            width: CardWidth::M,
            style: Style::Card,
            focus: None,
        }
    }

    fn subject_text(&self, subject: &str) -> String {
        if subject.is_empty() { self.t("no_subject") } else { subject.into() }
    }

    pub fn full_card(&self) -> View {
        let card = self.card;
        let width = match self.account_state {
            AccountState::Connected if card.is_full_screen => CardWidth::Full,
            AccountState::Connected => CardWidth::XL,
            _ => CardWidth::M,
        };
        let (root, focus) = if *self.account_state == AccountState::Connected {
            let card_rows =
                if card.is_full_screen { self.screen_rows } else { self.screen_rows.min(MAX_CARD_ROWS) };
            let question_rows = if card.delete_question.is_some() { DELETE_QUESTION_ROWS } else { 0 };
            let problem_rows = if self.new_mail_problem.is_some() { PROBLEM_ROWS } else { 0 };
            let content_rows =
                card_rows.saturating_sub(TOP_ROWS + question_rows + problem_rows).max(MIN_ROWS);
            let right_side = match (&card.editor, &card.opened_mail) {
                (Some(editor), _) if editor.asks_to_continue => self.continue_question(editor),
                (Some(editor), _) => self.draft_form(editor, content_rows),
                (None, Some(mail)) if !card.is_opening => self.mail_view(mail, content_rows),
                _ => {
                    let message = self.t(if card.is_opening { "loading" } else { "pick_a_message" });
                    text(message, TextSize::Small, "textFaint").id("state")
                }
            };
            let left_parts = vec![self.folder_list(content_rows), self.mail_list(content_rows).grow()];
            let left_side = line_aligned(3.0, Align::Start, left_parts);
            let both_sides = Kind::Grid { columns: 2, gap: 3.0, children: vec![left_side, right_side] };
            let focus = card.focus_id.clone().unwrap_or_else(|| "list".into());
            let mut nodes = vec![self.top_row()];
            nodes.extend(self.new_mail_problem.map(|_| self.new_mail_problem_line()));
            nodes.extend(card.delete_question.as_ref().map(|question| self.delete_question(question)));
            nodes.push(both_sides.into());
            (column(2.0, nodes), Some(focus))
        } else {
            let mut nodes = vec![small_wrapped_text(self.problem_text(), "textSoft").id("why").announce()];
            if matches!(self.account_state, AccountState::Locked | AccountState::Failed(_)) {
                let label = self.t("unlock");
                nodes.push(line(1.5, vec![button(label, "mailLocked", "unlock").id("unlock")]));
            }
            if matches!(self.account_state, AccountState::NoConnection(_) | AccountState::LoginDelayed(_)) {
                nodes.push(line(1.5, vec![self.try_again_button()]));
            }
            (column(2.0, nodes), None)
        };
        View { root, title: self.t("mail"), width, style: Style::Panel, focus }
    }

    fn try_again_button(&self) -> Node {
        button(self.t("try_again"), "refresh", "unlock").id("unlock")
    }

    /// Tells that new mail doesn't come. The mails that are there can still be read.
    fn new_mail_problem_line(&self) -> Node {
        let explanation = small_wrapped_text(self.problem_text(), "textSoft").id("why").grow().announce();
        line(1.5, vec![explanation, self.try_again_button()])
    }

    fn top_row(&self) -> Node {
        let card = self.card;
        let gmail_key = "search_gmail_syntax";
        let placeholder =
            self.t(if self.address.ends_with("@gmail.com") { gmail_key } else { "search_placeholder" });
        let search_field = TextField {
            placeholder,
            text: card.list_query.search_text.clone(),
            action: "search".into(),
            icon: "search".into(),
            ..TextField::default()
        };
        let search_node = Node::from(search_field).id(format!("search:{}", card.field_version)).grow();
        // The number of new mails. They aren't put in the list until the user asks for it.
        let new_mail_text =
            if card.new_mail_count > 0 { format!("+{}", card.new_mail_count) } else { String::new() };
        let refresh_button = button(&new_mail_text, "refresh", "refresh").id("refresh");
        let refresh_node =
            refresh_button.spoken(format!("{} {new_mail_text}", self.t("refresh")).trim().to_owned());
        let icon = if card.is_full_screen { "fullscreenExit" } else { "fullscreen" };
        let mut parts =
            vec![search_node, button(self.t("new"), "compose", "compose").id("compose"), refresh_node];
        parts.push(button("", icon, "whole").id("whole").spoken(self.t("full_screen")));
        if !card.message.is_empty() {
            parts.insert(1, text(&card.message, TextSize::Small, "textSoft").id("said").announce());
        }
        line(1.5, parts)
    }

    fn folder_list(&self, rows: u16) -> Node {
        let card = self.card;
        let is_searching = !card.list_query.search_text.is_empty();
        let folder_rows = card.folders.iter().enumerate().map(|(i, folder)| {
            let is_chosen = folder.name == card.list_query.folder && !is_searching;
            let label = if folder.role == FolderRole::Inbox { self.t("inbox") } else { folder.label.clone() };
            let row = Kind::Row {
                label,
                value: if folder.unread > 0 { folder.unread.to_string() } else { String::new() },
                icon: folder_icon(folder.role).into(),
                app: String::new(),
                color: is_chosen.then(|| Color::theme("accent")),
                action: Some(format!("folder:{i}")),
            };
            Node::from(row).id(format!("folder:{i}"))
        });
        scrollable(rows, column(0.0, folder_rows.collect())).id("folders")
    }

    fn mail_list(&self, rows: u16) -> Node {
        let card = self.card;
        let (list_query, page) = (&card.list_query, &card.page);
        let filter_chips = Filter::ALL
            .iter()
            .map(|(filter, key)| chip(self.t(key), list_query.filter == *filter, format!("filter:{key}")));
        let filter_line =
            Kind::Line { gap: 1.0, align: Align::Center, wrap: true, children: filter_chips.collect() };
        let empty_key = match list_query.filter {
            _ if card.is_loading => "loading",
            _ if !list_query.search_text.is_empty() => "no_matches",
            Filter::All => "nothing_here",
            Filter::Unread => "no_unread_mail",
            Filter::Starred => "no_starred_mail",
            Filter::Attachments => "no_mail_with_attachments",
        };
        let mail_choices = Kind::Choices {
            items: page.mails.iter().map(|mail| self.mail_item(mail)).collect(),
            marked: card.selected_uid.to_string(),
            action: "open".into(),
            mark_moved: Some("markMoved".into()),
            tiles: false,
            rows: rows.saturating_sub(4).max(4),
            empty: self.t(empty_key),
            takes_focus: true,
        };
        let name = match list_query.search_text.as_str() {
            "" => self.t("mail"),
            query => self.text_with("search", "query", query),
        };
        let mut nodes = vec![filter_line.into(), Node::from(mail_choices).id("list").spoken(name)];
        if page.total > 0 {
            let total_text = count_text(self.texts, "messages", page.total);
            let mut bottom_parts = vec![text(total_text, TextSize::Small, "textFaint").grow()];
            if page.mails.len() < page.total {
                let label =
                    format!("+{}", (page.total - page.mails.len()).min(crate::account_worker::PAGE_SIZE));
                bottom_parts.push(
                    button(&label, "", "more").id("more").spoken(format!("{} {label}", self.t("show"))),
                );
            }
            nodes.push(line(1.5, bottom_parts));
        }
        column(1.5, nodes)
    }

    fn mail_item(&self, mail: &MailSummary) -> ChoiceItem {
        let page = &self.card.page;
        let shows_recipients = self.card.folders.iter().any(|folder| {
            folder.name == page.folder && matches!(folder.role, FolderRole::Sent | FolderRole::Drafts)
        });
        let correspondent = if shows_recipients && !mail.to.is_empty() {
            let recipients = mail.to.iter().map(Person::name_or_address).collect::<Vec<_>>().join(", ");
            self.text_with("to_people", "people", &recipients)
        } else {
            mail.from.name_or_address().to_owned()
        };
        let (arrival_time, subject) =
            (self.date_time_format.received_time(mail.sent_at), self.subject_text(&mail.subject));
        let is_open = self
            .card
            .opened_mail
            .as_ref()
            .is_some_and(|opened_mail| opened_mail.uid == mail.uid && opened_mail.folder == page.folder);
        // A screen reader says in words what the icons show. Most of it comes last, so that those who move
        // quickly through the list hear who wrote and about what.
        let mut spoken_parts = Vec::new();
        spoken_parts.extend((!mail.is_seen).then(|| self.t("unread_folder")));
        spoken_parts.extend([correspondent.clone(), subject.clone(), arrival_time.clone()]);
        spoken_parts.extend(mail.is_starred.then(|| self.t("starred")));
        spoken_parts.extend(mail.has_attachment.then(|| self.t("with_attachments")));
        let (icon, color) = match mail {
            _ if mail.is_starred => ("folderStarred", "yellow"),
            _ if mail.has_attachment => ("attachment", if mail.is_seen { "textFaint" } else { "accent" }),
            _ if !mail.is_seen => ("mailUnread", "accent"),
            _ if mail.is_answered => ("reply", "textFaint"),
            _ => ("mailRead", "textFaint"),
        };
        ChoiceItem {
            id: mail.uid.to_string(),
            label: correspondent,
            on: is_open,
            detail: subject,
            value: arrival_time,
            icon: icon.into(),
            color: Some(Color::theme(color)),
            spoken: Some(spoken_parts.join(", ")),
            ..ChoiceItem::default()
        }
    }

    fn mail_view(&self, mail: &OpenedMail, rows: u16) -> Node {
        let subject = self.subject_text(&mail.subject);
        let from_line = self.text_with("from_sender", "sender", &mail.from.name_and_address());
        let sent_time = format!(
            "{} {}",
            self.date_time_format.date_with_year_at(mail.sent_at),
            self.date_time_format.time(mail.sent_at)
        );
        let mut lines = vec![from_line, self.text_with("to_people", "people", &format_people(&mail.to))];
        if !mail.cc.is_empty() {
            lines.push(self.text_with("cc_people", "people", &format_people(&mail.cc)));
        }
        lines.push(sent_time);
        let title = Kind::Text {
            text: subject.clone(),
            size: TextSize::Title,
            color: Some(Color::theme("text")),
            bold: true,
            wrap: true,
        };
        let (spoken, spoken_details) = (format!("{subject}, {}", lines[0]), lines[1..].join(", "));
        let mut head_nodes = vec![Node::from(title)];
        head_nodes.extend(lines.iter().map(|line_text| text(line_text, TextSize::Small, "textSoft")));
        let icon_button =
            |key: &str, icon: &str, action: &str| button("", icon, action).id(action).spoken(self.t(key));
        // The names of these two say what a press does, and so also how it is now.
        let (read_icon, read_key) =
            if mail.is_seen { ("mailRead", "mark_as_unread") } else { ("mailUnread", "mark_as_read") };
        let star_key = if mail.is_starred { "remove_the_star" } else { "add_a_star" };
        let star_button = Kind::Button {
            label: String::new(),
            icon: "folderStarred".into(),
            action: "star".into(),
            accent: mail.is_starred,
            key_prompt: String::new(),
        };
        let buttons = vec![
            button(self.t("reply"), "reply", "reply").id("reply"),
            icon_button("key_reply_all", "replyAll", "replyAll"),
            icon_button("forward", "forward", "forward"),
            icon_button("archive", "archive", "archive"),
            if is_trash(&self.card.folders, &mail.folder) {
                icon_button("delete_for_good", "trash", "deleteForGood")
            } else {
                icon_button("move_to_trash", "trash", "delete")
            },
            icon_button(read_key, read_icon, "read"),
            Node::from(star_button).id("star").spoken(self.t(star_key)),
        ];
        let mut nodes = vec![
            column(0.0, head_nodes).id("head").spoken(spoken).spoken_details(spoken_details),
            Kind::Line { gap: 1.0, align: Align::Center, wrap: true, children: buttons }.into(),
        ];
        if !mail.attachments.is_empty() {
            let attachment_buttons = mail.attachments.iter().map(|attachment| {
                let size = size_text(self.texts, attachment.size);
                let parts = vec![
                    glyph("attachment", TextSize::Small, "textSoft"),
                    text(&attachment.name, TextSize::Small, "text"),
                    text(&size, TextSize::Small, "textFaint"),
                ];
                let child = Kind::Frame {
                    color: Some(Color::theme("bgRaised")),
                    padding: 1.0,
                    child: Box::new(line(1.0, parts)),
                };
                let press = Kind::Press {
                    action: format!("file:{}", attachment.part_number),
                    aside: Some(format!("save:{}", attachment.part_number)),
                    child: Box::new(child.into()),
                };
                Node::from(press)
                    .id(format!("file:{}", attachment.part_number))
                    .spoken(format!("{}, {size}", attachment.name))
            });
            nodes.push(
                Kind::Line {
                    gap: 1.0,
                    align: Align::Center,
                    wrap: true,
                    children: attachment_buttons.collect(),
                }
                .into(),
            );
        }
        let hidden_count =
            mail.pictures.iter().filter(|picture| matches!(picture, MailPicture::OnWeb(..))).count();
        if hidden_count > 0 {
            let explanation =
                self.texts.t("pictures_from_the_web_are_hidden", &[("count", (hidden_count as f64).into())]);
            let children = vec![
                small_wrapped_text(explanation, "textSoft"),
                button(self.t("show"), "", "pictures").id("pictures"),
                button(self.t("always_from_this_sender"), "", "always").id("always"),
            ];
            nodes.push(Kind::Line { gap: 1.5, align: Align::Center, wrap: true, children }.into());
        }
        let body =
            scrollable(rows.saturating_sub(MAIL_HEAD_ROWS).max(MIN_ROWS), column(1.5, self.body_nodes(mail)));
        nodes.push(body.id(format!("body:{}:{}", mail.folder, mail.uid)));
        column(1.5, nodes)
    }

    /// Returns the mail's paragraphs, with the pictures between them. The keyboard focus can be moved from
    /// one paragraph to the next.
    fn body_nodes(&self, mail: &OpenedMail) -> Vec<Node> {
        let mut nodes = Vec::new();
        let mut link_count = 0;
        for (i, paragraph) in split_paragraphs(&mail.body).iter().enumerate() {
            let (mut runs, mut spoken, mut pictures_after) = (Vec::new(), String::new(), Vec::new());
            for piece in html::split_into_pieces(paragraph, &mail.links) {
                match piece {
                    TextPiece::Text(text) => {
                        spoken += &text;
                        runs.push(TextRun { text, ..TextRun::default() });
                    }
                    TextPiece::Link(link_text, address) => {
                        spoken += &link_text;
                        let action = Some(format!("link:{link_count}"));
                        link_count += 1;
                        runs.push(TextRun { text: link_text, action, hint: address, ..TextRun::default() });
                    }
                    TextPiece::Picture(number) => {
                        pictures_after.extend(mail.pictures.get(number).map(|picture| (number, picture)))
                    }
                }
            }
            if !spoken.trim().is_empty() {
                let color = Some(Color::theme("text"));
                let rich_text = Kind::Rich { runs, size: TextSize::Body, color, lines: None };
                nodes.push(column(0.0, vec![rich_text.into()]).id(format!("p:{i}")).spoken(spoken));
            }
            for (number, picture) in pictures_after {
                let picture_word = self.t("picture");
                match picture {
                    MailPicture::Loaded(path) => {
                        let picture_node = Kind::Picture { path: path.to_string_lossy().into(), ratio: None };
                        let aligned_picture = column_aligned(
                            0.0,
                            Align::Start,
                            vec![Node::from(picture_node).spoken(picture_word)],
                        );
                        nodes.push(aligned_picture.id(format!("picture:{number}")));
                    }
                    MailPicture::OnWeb(_, description) | MailPicture::Missing(description) => {
                        let description =
                            if description.is_empty() { picture_word } else { description.clone() };
                        nodes.push(text(format!("[{description}]"), TextSize::Small, "textFaint"));
                    }
                }
            }
        }
        nodes
    }

    /// Asks whether to delete a mail for good. Everything else in the card stays, such as a mail that the user is writing.
    fn delete_question(&self, question: &DeleteQuestion) -> Node {
        let (question_text, subject) = (self.t("delete_this_for_good"), self.subject_text(&question.subject));
        // The keyboard focus moves to this button, so a screen reader says the question with it.
        let cancel_button = button(self.t("cancel"), "", "keepMail").id("keepMail");
        let answers = vec![
            cancel_button.spoken_details(format!("{question_text} {subject}")),
            main_button(self.t("delete_for_good"), "trash", "confirmDelete").id("confirmDelete"),
        ];
        let nodes = vec![
            bold_text(question_text, TextSize::Body, "text"),
            text(subject, TextSize::Small, "textSoft"),
            line(1.5, answers),
        ];
        column(1.0, nodes).id("deleteQuestion").on_escape("keepMail")
    }

    /// Asks what to do with the mail that the user was writing when the card closed.
    fn continue_question(&self, editor: &DraftEditor) -> Node {
        let draft = &editor.draft;
        let recipients_line = if draft.to.trim().is_empty() {
            String::new()
        } else {
            self.text_with("to_people", "people", draft.to.trim())
        };
        let about_lines = [recipients_line, self.subject_text(draft.subject.trim())];
        let about_lines: Vec<_> = about_lines.into_iter().filter(|line_text| !line_text.is_empty()).collect();
        let continue_button = main_button(self.t("keep_writing"), "compose", "goOn");
        let question = self.t("you_were_writing");
        let answers = vec![
            // The keyboard focus starts here, so a screen reader says the question with it.
            continue_button.id("goOn").spoken_details([question.clone(), about_lines.join(", ")].join(" ")),
            button(self.t("save_draft"), "folderDrafts", "keep").id("keep"),
            button(self.t("discard"), "trash", "discard").id("discard"),
        ];
        let mut nodes = vec![bold_text(question, TextSize::Body, "text")];
        nodes.extend(about_lines.into_iter().map(|line_text| small_wrapped_text(line_text, "textSoft")));
        nodes.push(Kind::Line { gap: 1.5, align: Align::Center, wrap: true, children: answers }.into());
        column(1.5, nodes).id("back")
    }

    /// Asks whether to save a mail that the user is about to leave. `remembers_answer` is whether the answer
    /// is used from now on.
    fn save_question(&self, remembers_answer: bool) -> [Node; 3] {
        let save_button = main_button(self.t("save_draft"), "folderDrafts", &format!("leave:{SAVE}"));
        // It is a switch, so that it doesn't look like one more answer.
        let remember_toggle = Kind::Toggle {
            label: self.t("dont_ask_again"),
            icon: String::new(),
            on: remembers_answer,
            action: "dontAsk".into(),
        };
        let answers = vec![
            save_button.id("saveDraft"),
            button(self.t("dont_save"), "", &format!("leave:{DISCARD}")).id("dontSave"),
            button(self.t("keep_writing"), "", "stay").id("stay"),
        ];
        let question = text(self.t("save_as_a_draft"), TextSize::Body, "text").id("leaves").announce();
        let answers = Kind::Line { gap: 1.5, align: Align::Center, wrap: true, children: answers };
        [question, answers.into(), Node::from(remember_toggle).id("dontAsk")]
    }

    fn draft_form(&self, editor: &DraftEditor, rows: u16) -> Node {
        let DraftEditor {
            draft,
            shown_draft,
            field_version,
            shows_cc,
            send_request,
            suggestions,
            is_suggesting_cc,
            has_asked_for_subject,
            ..
        } = editor;
        let make_field = |name: &str, key: &str, text: &str, has_suggestions: bool| {
            let text_field = TextField {
                label: self.t(key),
                text: text.into(),
                action: format!("{name}:done"),
                edited: Some(name.into()),
                picks: has_suggestions.then(|| "people".into()),
                ..TextField::default()
            };
            Node::from(text_field).id(format!("{name}:{field_version}"))
        };
        let suggestion_list = || {
            let choice_item = |(i, person): (usize, &Person)| ChoiceItem {
                id: i.to_string(),
                label: person.name_or_address().into(),
                detail: if person.name.is_empty() { String::new() } else { person.address.clone() },
                ..ChoiceItem::default()
            };
            let choices = Kind::Choices {
                items: suggestions.iter().enumerate().map(choice_item).collect(),
                marked: "0".into(),
                action: "person".into(),
                mark_moved: None,
                tiles: false,
                rows: (suggestions.len() as u16 * 2).min(MIN_ROWS),
                empty: String::new(),
                takes_focus: false,
            };
            Node::from(choices).id("people").spoken(self.t("add_a_recipient"))
        };
        let (suggests_to, suggests_cc) =
            (!suggestions.is_empty() && !is_suggesting_cc, !suggestions.is_empty() && *is_suggesting_cc);
        let mut nodes = vec![make_field("to", "to_label", &shown_draft.to, suggests_to)];
        nodes.extend(suggests_to.then(suggestion_list));
        if *shows_cc {
            nodes.push(make_field("cc", "cc_label", &shown_draft.cc, suggests_cc));
            nodes.extend(suggests_cc.then(suggestion_list));
        }
        // The keyboard focus moves here when the pill asks for a subject. A screen reader then stops reading
        // the question, so it is said with the field too.
        let subject_question = if *has_asked_for_subject && draft.subject.trim().is_empty() {
            self.t("ask_for_subject")
        } else {
            String::new()
        };
        nodes.push(
            make_field("subject", "subject", &shown_draft.subject, false).spoken_details(subject_question),
        );
        let body_field = Kind::TextArea {
            label: String::new(),
            text: shown_draft.body.clone(),
            rows: rows.saturating_sub(ROWS_AROUND_DRAFT).max(MIN_ROWS),
            action: "send".into(),
            edited: Some("body".into()),
        };
        nodes.push(Node::from(body_field).id(format!("body:{field_version}")).spoken(self.t("your_message")));
        if !draft.attached_files.is_empty() {
            let file_buttons = draft.attached_files.iter().enumerate().map(|(i, file)| {
                let name = file.file_name().unwrap_or_default().to_string_lossy().into_owned();
                let action = format!("drop:{i}");
                let spoken = self.text_with("remove_this", "name", &name);
                button(&name, "dismiss", &action).id(&action).spoken(spoken)
            });
            nodes.push(
                Kind::Line { gap: 1.0, align: Align::Center, wrap: true, children: file_buttons.collect() }
                    .into(),
            );
        }
        if let Some(is_always) = editor.save_question {
            nodes.extend(self.save_question(is_always));
            return column(1.5, nodes).on_escape("stay");
        }
        let send_button =
            main_button(self.t(if send_request.is_some() { "sending" } else { "send" }), "send", "send");
        let mut buttons = vec![send_button.id("send")];
        buttons.push(button(self.t("cancel"), "", "cancel").id("cancel"));
        buttons.push(button(self.t("attach"), "attachment", "attach").id("attach"));
        if !shows_cc {
            buttons.push(button(self.t("cc_label"), "", "withCc").id("withCc"));
        }
        buttons.push(text(self.t("ctrl_enter_sends_esc_cancels"), TextSize::Small, "textFaint"));
        nodes.push(Kind::Line { gap: 1.5, align: Align::Center, wrap: true, children: buttons }.into());
        column(1.5, nodes).on_escape("cancel")
    }
}

/// Splits a mail's text into the paragraphs that are shown.
pub fn split_paragraphs(body: &str) -> Vec<String> {
    let paragraphs: Vec<_> = body.split("\n\n").collect();
    paragraphs
        .chunks(paragraphs.len().div_ceil(MAX_PARAGRAPHS).max(1))
        .map(|group| group.join("\n\n"))
        .collect()
}

/// Whether the folder is the trash, where a mail can only be deleted for good.
pub fn is_trash(folders: &[Folder], folder_name: &str) -> bool {
    folders.iter().any(|folder| folder.name == folder_name && folder.role == FolderRole::Trash)
}

fn folder_icon(role: FolderRole) -> &'static str {
    match role {
        FolderRole::Inbox => "folderInbox",
        FolderRole::Starred => "folderStarred",
        FolderRole::Important => "folderImportant",
        FolderRole::Sent => "folderSent",
        FolderRole::Drafts => "folderDrafts",
        FolderRole::All => "folderAll",
        FolderRole::Junk => "folderJunk",
        FolderRole::Trash => "folderTrash",
        FolderRole::UserFolder => "folder",
    }
}

/// Returns a text with a number of mails, such as "1 mail" or "2 mails".
fn count_text(texts: &Texts, key: &str, count: usize) -> String {
    texts.t(key, &[("count", count.into())])
}

/// Returns the size of a file as a text, such as "2.5 MB".
fn size_text(texts: &Texts, bytes: u64) -> String {
    let (key, number) = match bytes {
        0..1_000 => ("size_bytes", bytes.to_string()),
        1_000..1_000_000 => ("size_kilobytes", (bytes / 1_000).to_string()),
        _ => ("size_megabytes", texts.format_number(bytes as f64 / 1e6, 1)),
    };
    texts.t(key, &[("number", number.into())])
}

#[cfg(test)]
mod tests {
    use super::*;
    use ostrobar_protocol::message::Surroundings;

    #[test]
    fn only_the_trash_deletes_for_good() {
        let folder = |name: &str, role| Folder { name: name.into(), label: name.into(), role, unread: 0 };
        let folders = [folder("INBOX", FolderRole::Inbox), folder("Trash", FolderRole::Trash)];
        assert!(is_trash(&folders, "Trash"));
        assert!(!is_trash(&folders, "INBOX"));
        assert!(
            !is_trash(&[folder("Trash", FolderRole::UserFolder)], "Trash"),
            "the server decides which it is"
        );
    }

    #[test]
    fn one_mail_and_several() {
        let mail_counts = |language: &str| {
            let surroundings = Surroundings { language: language.into(), ..Default::default() };
            let texts = ostrobar_pill::load_texts(&surroundings);
            [1, 2, 25].map(|count| count_text(&texts, "messages", count))
        };
        assert_eq!(mail_counts("en"), ["1 mail", "2 mails", "25 mails"]);
        assert_eq!(mail_counts("sv"), ["1 mejl", "2 mejl", "25 mejl"]);
        assert_eq!(mail_counts("ro"), ["1 e-mail", "2 e-mailuri", "25 de e-mailuri"]);
        let texts = ostrobar_pill::load_texts(&Surroundings { language: "en".into(), ..Default::default() });
        let hidden_mails = |count| count_text(&texts, "more_click_the_envelope", count);
        assert_eq!(hidden_mails(1), "1 more. Click the envelope to see the mail");
        assert_eq!(hidden_mails(3), "3 more. Click the envelope to see them");
    }

    #[test]
    fn sizes() {
        let size_texts = |language: &str, locale: &str| {
            let surroundings =
                Surroundings { language: language.into(), locale: locale.into(), ..Default::default() };
            let texts = ostrobar_pill::load_texts(&surroundings);
            [12, 340_900, 2_500_000].map(|bytes| size_text(&texts, bytes))
        };
        assert_eq!(size_texts("en", "en_GB"), ["12 B", "340 kB", "2.5 MB"]);
        assert_eq!(size_texts("fr", "fr_FR"), ["12 o", "340 ko", "2,5 Mo"]);
    }
}
