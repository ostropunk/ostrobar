//! What the pill shows: the envelope on the bar, the peek with the newest unread mails, and the full card.
//! The full card has the folders, a list, and a mail or a draft.

use crate::{
    html::{self, Piece},
    letters::Draft,
    model::{Envelope, Letter, Person, Picture},
    office::{Filter, Folder, Page, Role, Wanted},
};
use ostrobar_pill::{
    Clock, Words,
    parts::{aligned, bold, button, chip, column, glyph, line, line_aligned, scroll, small, text},
};
use ostrobar_protocol::{
    look::{Align, CardWidth, Color, TextSize},
    node::{Item, Kind, Node, Run},
    view::{Style, View},
};

/// The most rows of text in the full card, unless it fills the screen.
const ROWS: u16 = 28;
/// The fewest rows of text for the full card, and for a text in it.
const FEWEST: u16 = 8;
/// The rows above the list and the mail.
const TOP: u16 = 2;
/// The rows above the mail's text.
const HEAD: u16 = 9;
/// The rows around a draft's text.
const AROUND: u16 = 12;
/// The most paragraphs that are shown separately, because a view can only have a limited number of elements.
/// If there are more, several are shown as one.
const PARAGRAPHS: usize = 300;

/// How far the pill has come with the account.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Door {
    /// There is no account.
    NoAccount,
    /// The keyring is locked, or the password isn't in it.
    Locked,
    Opening,
    Failed(String),
    Open,
}

/// A mail that the user is writing.
#[derive(Debug, Clone, Default)]
pub struct Writing {
    pub draft: Draft,
    /// The draft as it was when its fields were created, or when the pill last changed them. The bar itself
    /// keeps what the user types after that.
    pub opened: Draft,
    /// The number of the draft. It is part of the ids of the fields, so that a new draft gets new fields.
    pub round: u32,
    pub with_cc: bool,
    pub sending: bool,
    /// Suggestions for the name that the user is typing. They belong to Cc if `in_cc` is true, and otherwise
    /// to To.
    pub people: Vec<Person>,
    pub in_cc: bool,
    /// The user has tried to send the mail without a subject, and has been asked for one. The next time, the
    /// mail is sent without it.
    pub asked: bool,
    /// The ids of the drafts of this mail that are saved on the server. There is more than one only until the
    /// server has answered.
    pub kept: Vec<String>,
    /// The draft as it was when it was last saved, or when the user started on it.
    pub saved: Draft,
    /// Set while the user is asked whether to save the mail before leaving it. It is true if the answer is
    /// used from now on, without asking.
    pub leaves: Option<bool>,
    /// The card has closed since the user wrote this, so the next time it opens, the user is asked what to do
    /// with it.
    pub is_back: bool,
}

/// What to do with a mail that the user leaves without sending it. These are the values of the setting.
pub const SAVE: &str = "save";
pub const DISCARD: &str = "discard";

/// The state of the full card.
#[derive(Debug, Default)]
pub struct Client {
    pub folders: Vec<Folder>,
    pub wanted: Wanted,
    pub page: Page,
    pub loading: bool,
    /// A number that goes up for each draft, and when the user chooses a folder. It is part of the search
    /// field's id, and a new id gives a new field.
    pub round: u32,
    /// The number of the mail that is chosen in the list, or 0.
    pub at: u32,
    pub letter: Option<Letter>,
    pub opening: bool,
    pub writing: Option<Writing>,
    /// The card fills the whole screen.
    pub whole: bool,
    /// A message to the user about what went wrong or what was done.
    pub said: String,
    /// The number of new mails that aren't in the list yet. The list doesn't change by itself.
    pub news: usize,
    /// The id of the element that gets the keyboard focus first.
    pub focus: Option<String>,
}

pub struct Shown<'a> {
    pub words: &'a Words,
    pub clock: &'a Clock,
    pub door: &'a Door,
    pub address: &'a str,
    pub unread: usize,
    pub newest: &'a [Envelope],
    pub client: &'a Client,
    /// How many rows of text there is space for on the screen.
    pub rows: u16,
}

impl Shown<'_> {
    fn t(&self, key: &str) -> String {
        self.words.t(key, &[])
    }

    fn with(&self, key: &str, name: &str, value: &str) -> String {
        self.words.t(key, &[(name, value.into())])
    }

    pub fn tab(&self) -> View {
        let mail = self.t("mail");
        let (icon, color, said) = match self.door {
            Door::Open if self.unread > 0 => {
                let unread = self.unread.to_string();
                ("mailUnread", "text", format!("{mail}, {}", self.with("unread", "unread", &unread)))
            }
            Door::Open => ("mail", "textDim", mail),
            Door::Opening => ("mail", "textFaint", format!("{mail}, {}", self.t("connecting"))),
            Door::NoAccount | Door::Failed(_) => ("mailError", "warning", format!("{mail}, {}", self.why())),
            Door::Locked => ("mailLocked", "textDim", format!("{mail}, {}", self.why())),
        };
        let mut parts = vec![glyph(icon, TextSize::Body, color)];
        if *self.door == Door::Open && self.unread > 0 {
            parts.push(text(self.unread.to_string(), TextSize::Body, "text"));
        }
        let mut root = line(1.0, parts);
        if matches!(self.door, Door::Locked | Door::Failed(_)) {
            let press = Kind::Press { action: "unlock".into(), aside: None, child: Box::new(root) };
            root = Node::from(press).id("unlock").spoken(said.clone());
        }
        View { root, name: said, width: CardWidth::M, style: Style::Card, focus: None }
    }

    /// Explains why no mail can be shown.
    fn why(&self) -> String {
        match self.door {
            Door::NoAccount => self.t("no_account"),
            Door::Locked => self.t("waiting_for_the_keyring"),
            Door::Failed(why) if why.is_empty() => self.t("password_command_failed"),
            Door::Failed(why) => why.clone(),
            Door::Opening | Door::Open => self.t("connecting"),
        }
    }

    pub fn peek(&self) -> View {
        let mut all = Vec::new();
        if *self.door != Door::Open {
            all.push(small(self.why(), "textSoft"));
        } else if self.newest.is_empty() {
            all.push(text(self.t("no_unread_mail"), TextSize::Small, "textFaint"));
        }
        all.extend(self.newest.iter().map(|mail| {
            let (from, when, subject) =
                (mail.from.who(), self.clock.when(mail.date), self.subject(&mail.subject));
            let top =
                vec![bold(from, TextSize::Body, "text").grow(), text(&when, TextSize::Small, "textFaint")];
            let child = column(0.0, vec![line(1.0, top), text(&subject, TextSize::Small, "textDim")]);
            let child =
                Kind::Frame { color: Some(Color::theme("clear")), padding: 1.0, child: Box::new(child) };
            let action = format!("new:{}", mail.uid);
            Node::from(Kind::Press { action: action.clone(), aside: None, child: Box::new(child.into()) })
                .id(action)
                .spoken([from, &subject, &when].join(", "))
        }));
        if self.unread > self.newest.len() && *self.door == Door::Open {
            let more = (self.unread - self.newest.len()).to_string();
            all.push(text(
                self.with("more_click_the_envelope", "count", &more),
                TextSize::Small,
                "textFaint",
            ));
        }
        View {
            root: column(1.0, all),
            name: self.t("mail"),
            width: CardWidth::M,
            style: Style::Card,
            focus: None,
        }
    }

    fn subject(&self, subject: &str) -> String {
        if subject.is_empty() { self.t("no_subject") } else { subject.into() }
    }

    pub fn client(&self) -> View {
        let client = self.client;
        let width = match self.door {
            Door::Open if client.whole => CardWidth::Full,
            Door::Open => CardWidth::XL,
            _ => CardWidth::M,
        };
        let (root, focus) = if *self.door == Door::Open {
            let rows = if client.whole { self.rows } else { self.rows.min(ROWS) };
            let rows = rows.saturating_sub(TOP).max(FEWEST);
            let right = match (&client.writing, &client.letter) {
                (Some(writing), _) if writing.is_back => self.welcome_back(writing),
                (Some(writing), _) => self.compose(writing, rows),
                (None, Some(letter)) if !client.opening => self.reader(letter, rows),
                _ => {
                    let says = self.t(if client.opening { "loading" } else { "pick_a_message" });
                    text(says, TextSize::Small, "textFaint").id("state")
                }
            };
            let beside = vec![self.folders(rows), self.list(rows).grow()];
            let left = line_aligned(3.0, Align::Start, beside);
            let body = Kind::Grid { columns: 2, gap: 3.0, children: vec![left, right] };
            let focus = client.focus.clone().unwrap_or_else(|| "list".into());
            (column(2.0, vec![self.top(), body.into()]), Some(focus))
        } else {
            let mut all = vec![small(self.why(), "textSoft").id("why").announce()];
            if matches!(self.door, Door::Locked | Door::Failed(_)) {
                let label = self.t("unlock");
                all.push(line(1.5, vec![button(label, "mailLocked", "unlock").id("unlock")]));
            }
            (column(2.0, all), None)
        };
        View { root, name: self.t("mail"), width, style: Style::Panel, focus }
    }

    fn top(&self) -> Node {
        let client = self.client;
        let gmail = "search_gmail_syntax";
        let placeholder = self.t(if self.address.ends_with("@gmail.com") { gmail } else { "search_2" });
        let search = Kind::TextField {
            label: String::new(),
            placeholder: placeholder.clone(),
            text: client.wanted.query.clone(),
            action: "search".into(),
            edited: None,
            icon: "search".into(),
            picks: None,
            ready: false,
        };
        let search = Node::from(search).id(format!("search:{}", client.round)).spoken(placeholder).grow();
        // The number of new mails. They aren't put in the list until the user asks for it.
        let news = if client.news > 0 { format!("+{}", client.news) } else { String::new() };
        let refresh = button(&news, "refresh", "refresh").id("refresh");
        let refresh = refresh.spoken(format!("{} {news}", self.t("refresh")).trim().to_owned());
        let icon = if client.whole { "fullscreenExit" } else { "fullscreen" };
        let mut parts = vec![search, button(self.t("new"), "compose", "compose").id("compose"), refresh];
        parts.push(button("", icon, "whole").id("whole").spoken(self.t("full_screen")));
        if !client.said.is_empty() {
            parts.insert(1, text(&client.said, TextSize::Small, "textSoft").id("said").announce());
        }
        line(1.5, parts)
    }

    fn folders(&self, rows: u16) -> Node {
        let client = self.client;
        let searches = !client.wanted.query.is_empty();
        let rows_of = client.folders.iter().enumerate().map(|(i, folder)| {
            let chosen = folder.name == client.wanted.folder && !searches;
            let label = if folder.role == Role::Inbox { self.t("inbox") } else { folder.label.clone() };
            let row = Kind::Row {
                label,
                value: if folder.unread > 0 { folder.unread.to_string() } else { String::new() },
                icon: icon(folder.role).into(),
                app: String::new(),
                color: chosen.then(|| Color::theme("accent")),
                action: Some(format!("folder:{i}")),
            };
            Node::from(row).id(format!("folder:{i}"))
        });
        scroll(rows, column(0.0, rows_of.collect())).id("folders")
    }

    fn list(&self, rows: u16) -> Node {
        let client = self.client;
        let (wanted, page) = (&client.wanted, &client.page);
        let chips = Filter::ALL
            .iter()
            .map(|(filter, key)| chip(self.t(key), wanted.filter == *filter, format!("filter:{key}")));
        let chips = Kind::Line { gap: 1.0, align: Align::Center, wrap: true, children: chips.collect() };
        let empty = match wanted.filter {
            _ if client.loading => "loading",
            _ if !wanted.query.is_empty() => "no_matches",
            Filter::All => "nothing_here",
            Filter::Unread => "no_unread_mail",
            Filter::Starred => "no_starred_mail",
            Filter::Attachments => "no_mail_with_attachments",
        };
        let mails = Kind::Choices {
            items: page.mails.iter().map(|mail| self.item(mail)).collect(),
            current: client.at.to_string(),
            action: "open".into(),
            at: Some("at".into()),
            tiles: false,
            rows: rows.saturating_sub(4).max(4),
            empty: self.t(empty),
            alone: true,
        };
        let name = match wanted.query.as_str() {
            "" => self.t("mail"),
            query => self.with("search", "query", query),
        };
        let mut all = vec![chips.into(), Node::from(mails).id("list").spoken(name)];
        if page.total > 0 {
            let total = self.with("messages", "total", &page.total.to_string());
            let mut end = vec![text(total, TextSize::Small, "textFaint").grow()];
            if page.mails.len() < page.total {
                let label = format!("+{}", (page.total - page.mails.len()).min(crate::office::PAGE));
                end.push(button(&label, "", "more").id("more").spoken(format!("{} {label}", self.t("show"))));
            }
            all.push(line(1.5, end));
        }
        column(1.5, all)
    }

    fn item(&self, mail: &Envelope) -> Item {
        let page = &self.client.page;
        let sent = self
            .client
            .folders
            .iter()
            .any(|one| one.name == page.folder && matches!(one.role, Role::Sent | Role::Drafts));
        let who = if sent && !mail.to.is_empty() {
            let people = mail.to.iter().map(Person::who).collect::<Vec<_>>().join(", ");
            self.with("to", "people", &people)
        } else {
            mail.from.who().to_owned()
        };
        let (when, subject) = (self.clock.when(mail.date), self.subject(&mail.subject));
        let open =
            self.client.letter.as_ref().is_some_and(|one| one.uid == mail.uid && one.folder == page.folder);
        // A screen reader says in words what the icons show. Most of it comes last, so that those who move
        // quickly through the list hear who wrote and about what.
        let mut said = Vec::new();
        said.extend((!mail.seen).then(|| self.t("unread_2")));
        said.extend([who.clone(), subject.clone(), when.clone()]);
        said.extend(mail.starred.then(|| self.t("starred")));
        said.extend(mail.attachment.then(|| self.t("with_attachments")));
        let (icon, color) = match mail {
            _ if mail.starred => ("folderStarred", "yellow"),
            _ if mail.attachment => ("attachment", if mail.seen { "textFaint" } else { "accent" }),
            _ if !mail.seen => ("mailUnread", "accent"),
            _ if mail.answered => ("reply", "textFaint"),
            _ => ("mailRead", "textFaint"),
        };
        Item {
            id: mail.uid.to_string(),
            label: who,
            on: open,
            detail: subject,
            value: when,
            icon: icon.into(),
            color: Some(Color::theme(color)),
            spoken: Some(said.join(", ")),
            ..Item::default()
        }
    }

    fn reader(&self, letter: &Letter, rows: u16) -> Node {
        let subject = self.subject(&letter.subject);
        let from = self.with("from", "sender", &letter.from.whole());
        let when = format!("{} {}", self.clock.date(letter.date), self.clock.time(letter.date));
        let names = |people: &[Person]| people.iter().map(Person::whole).collect::<Vec<_>>().join(", ");
        let mut lines = vec![from, self.with("to", "people", &names(&letter.to))];
        if !letter.cc.is_empty() {
            lines.push(self.with("cc", "people", &names(&letter.cc)));
        }
        lines.push(when);
        let title = Kind::Text {
            text: subject.clone(),
            size: TextSize::Title,
            color: Some(Color::theme("text")),
            bold: true,
            wrap: true,
        };
        let (said, more) = (format!("{subject}, {}", lines[0]), lines[1..].join(", "));
        let mut head = vec![Node::from(title)];
        head.extend(lines.iter().map(|one| text(one, TextSize::Small, "textSoft")));
        let does =
            |key: &str, icon: &str, action: &str| button("", icon, action).id(action).spoken(self.t(key));
        // The names of these two say what a press does, and so also how it is now.
        let (read, marks) =
            if letter.seen { ("mailRead", "mark_as_unread") } else { ("mailUnread", "mark_as_read") };
        let stars = if letter.starred { "remove_the_star" } else { "add_a_star" };
        let star = Kind::Button {
            label: String::new(),
            icon: "folderStarred".into(),
            action: "star".into(),
            accent: letter.starred,
            listens: String::new(),
        };
        let children = vec![
            button(self.t("reply"), "reply", "reply").id("reply"),
            does("key_reply_all", "replyAll", "replyAll"),
            does("forward", "forward", "forward"),
            does("archive", "archive", "archive"),
            does("move_to_trash", "trash", "delete"),
            does(marks, read, "read"),
            Node::from(star).id("star").spoken(self.t(stars)),
        ];
        let mut all = vec![
            column(0.0, head).id("head").spoken(said).details(more),
            Kind::Line { gap: 1.0, align: Align::Center, wrap: true, children }.into(),
        ];
        if !letter.attachments.is_empty() {
            let files = letter.attachments.iter().map(|file| {
                let size = size_text(self.words, file.size);
                let parts = vec![
                    glyph("attachment", TextSize::Small, "textSoft"),
                    text(&file.name, TextSize::Small, "text"),
                    text(&size, TextSize::Small, "textFaint"),
                ];
                let child = Kind::Frame {
                    color: Some(Color::theme("bgRaised")),
                    padding: 1.0,
                    child: Box::new(line(1.0, parts)),
                };
                let press = Kind::Press {
                    action: format!("file:{}", file.part),
                    aside: Some(format!("save:{}", file.part)),
                    child: Box::new(child.into()),
                };
                Node::from(press).id(format!("file:{}", file.part)).spoken(format!("{}, {size}", file.name))
            });
            all.push(
                Kind::Line { gap: 1.0, align: Align::Center, wrap: true, children: files.collect() }.into(),
            );
        }
        let hidden = letter.pictures.iter().filter(|one| matches!(one, Picture::Away(..))).count();
        if hidden > 0 {
            let says = self.words.t("pictures_from_the_web_are_hidden", &[("count", (hidden as f64).into())]);
            let children = vec![
                small(says, "textSoft"),
                button(self.t("show"), "", "pictures").id("pictures"),
                button(self.t("always_from_this_sender"), "", "always").id("always"),
            ];
            all.push(Kind::Line { gap: 1.5, align: Align::Center, wrap: true, children }.into());
        }
        let body = scroll(rows.saturating_sub(HEAD).max(FEWEST), column(1.5, self.body(letter)));
        all.push(body.id(format!("body:{}:{}", letter.folder, letter.uid)));
        column(1.5, all)
    }

    /// Returns the mail's paragraphs, with the pictures between them. The keyboard focus can be moved from
    /// one paragraph to the next.
    fn body(&self, letter: &Letter) -> Vec<Node> {
        let mut all = Vec::new();
        let mut links = 0;
        for (i, some) in paragraphs(&letter.body).iter().enumerate() {
            let (mut runs, mut said, mut after) = (Vec::new(), String::new(), Vec::new());
            for piece in html::pieces(some, &letter.links) {
                match piece {
                    Piece::Text(text) => {
                        said += &text;
                        runs.push(Run { text, ..Run::default() });
                    }
                    Piece::Link(says, to) => {
                        said += &says;
                        let action = Some(format!("link:{links}"));
                        links += 1;
                        runs.push(Run { text: says, action, hint: to, ..Run::default() });
                    }
                    Piece::Picture(number) => {
                        after.extend(letter.pictures.get(number).map(|one| (number, one)))
                    }
                }
            }
            if !said.trim().is_empty() {
                let color = Some(Color::theme("text"));
                let rich = Kind::Rich { runs, size: TextSize::Body, color, lines: None };
                all.push(column(0.0, vec![rich.into()]).id(format!("p:{i}")).spoken(said));
            }
            for (number, picture) in after {
                let word = self.t("picture");
                match picture {
                    Picture::Here(path) => {
                        let picture = Kind::Picture { path: path.to_string_lossy().into(), ratio: None };
                        let shown = aligned(0.0, Align::Start, vec![Node::from(picture).spoken(word)]);
                        all.push(shown.id(format!("picture:{number}")));
                    }
                    Picture::Away(_, says) | Picture::Gone(says) => {
                        let says = if says.is_empty() { word } else { says.clone() };
                        all.push(text(format!("[{says}]"), TextSize::Small, "textFaint"));
                    }
                }
            }
        }
        all
    }

    /// Asks what to do with the mail that the user was writing when the card closed.
    fn welcome_back(&self, writing: &Writing) -> Node {
        let draft = &writing.draft;
        let to = if draft.to.trim().is_empty() {
            String::new()
        } else {
            self.with("to", "people", draft.to.trim())
        };
        let about = [to, self.subject(draft.subject.trim())];
        let about: Vec<_> = about.into_iter().filter(|one| !one.is_empty()).collect();
        let go_on = Kind::Button {
            label: self.t("keep_writing"),
            icon: "compose".into(),
            action: "goOn".into(),
            accent: true,
            listens: String::new(),
        };
        let question = self.t("you_were_writing");
        let answers = vec![
            // The keyboard focus starts here, so a screen reader says the question with it.
            Node::from(go_on).id("goOn").details([question.clone(), about.join(", ")].join(" ")),
            button(self.t("save_draft"), "folderDrafts", "keep").id("keep"),
            button(self.t("discard"), "trash", "discard").id("discard"),
        ];
        let mut all = vec![bold(question, TextSize::Body, "text")];
        all.extend(about.into_iter().map(|one| small(one, "textSoft")));
        all.push(Kind::Line { gap: 1.5, align: Align::Center, wrap: true, children: answers }.into());
        column(1.5, all).id("back")
    }

    /// Asks whether to save a mail that the user is about to leave. `always` is whether the answer is used from
    /// now on.
    fn asks_to_save(&self, always: bool) -> [Node; 3] {
        let save = Kind::Button {
            label: self.t("save_draft"),
            icon: "folderDrafts".into(),
            action: format!("leave:{SAVE}"),
            accent: true,
            listens: String::new(),
        };
        // It is a switch, so that it doesn't look like one more answer.
        let dont_ask = Kind::Toggle {
            label: self.t("dont_ask_again"),
            icon: String::new(),
            on: always,
            action: "dontAsk".into(),
        };
        let answers = vec![
            Node::from(save).id("saveDraft"),
            button(self.t("dont_save"), "", &format!("leave:{DISCARD}")).id("dontSave"),
            button(self.t("keep_writing"), "", "stay").id("stay"),
        ];
        let question = text(self.t("save_as_a_draft"), TextSize::Body, "text").id("leaves").announce();
        let answers = Kind::Line { gap: 1.5, align: Align::Center, wrap: true, children: answers };
        [question, answers.into(), Node::from(dont_ask).id("dontAsk")]
    }

    fn compose(&self, writing: &Writing, rows: u16) -> Node {
        let Writing { draft, opened, round, with_cc, sending, people, in_cc, asked, .. } = writing;
        let field = |name: &str, key: &str, text: &str, picks: bool| {
            let field = Kind::TextField {
                label: self.t(key),
                placeholder: String::new(),
                text: text.into(),
                action: format!("{name}:done"),
                edited: Some(name.into()),
                icon: String::new(),
                picks: picks.then(|| "people".into()),
                ready: false,
            };
            Node::from(field).id(format!("{name}:{round}"))
        };
        let suggested = || {
            let item = |(i, one): (usize, &Person)| Item {
                id: i.to_string(),
                label: one.who().into(),
                detail: if one.name.is_empty() { String::new() } else { one.addr.clone() },
                ..Item::default()
            };
            let choices = Kind::Choices {
                items: people.iter().enumerate().map(item).collect(),
                current: "0".into(),
                action: "person".into(),
                at: None,
                tiles: false,
                rows: (people.len() as u16 * 2).min(FEWEST),
                empty: String::new(),
                alone: false,
            };
            Node::from(choices).id("people").spoken(self.t("add_a_recipient"))
        };
        let (asks_to, asks_cc) = (!people.is_empty() && !in_cc, !people.is_empty() && *in_cc);
        let mut all = vec![field("to", "to_2", &opened.to, asks_to)];
        all.extend(asks_to.then(suggested));
        if *with_cc {
            all.push(field("cc", "cc_2", &opened.cc, asks_cc));
            all.extend(asks_cc.then(suggested));
        }
        // The keyboard focus moves here when the pill asks for a subject. A screen reader then stops reading
        // the question, so it is said with the field too.
        let asks =
            if *asked && draft.subject.trim().is_empty() { self.t("ask_for_subject") } else { String::new() };
        all.push(field("subject", "subject", &opened.subject, false).details(asks));
        let area = Kind::TextArea {
            label: String::new(),
            text: opened.body.clone(),
            rows: rows.saturating_sub(AROUND).max(FEWEST),
            action: "send".into(),
            edited: Some("body".into()),
        };
        all.push(Node::from(area).id(format!("body:{round}")).spoken(self.t("your_message")));
        if !draft.files.is_empty() {
            let files = draft.files.iter().enumerate().map(|(i, file)| {
                let name = file.file_name().unwrap_or_default().to_string_lossy().into_owned();
                let action = format!("drop:{i}");
                let says = self.with("remove_this", "name", &name);
                button(&name, "dismiss", &action).id(&action).spoken(says)
            });
            all.push(
                Kind::Line { gap: 1.0, align: Align::Center, wrap: true, children: files.collect() }.into(),
            );
        }
        if let Some(always) = writing.leaves {
            all.extend(self.asks_to_save(always));
            return column(1.5, all).back("stay");
        }
        let send = Kind::Button {
            label: self.t(if *sending { "sending" } else { "send" }),
            icon: "send".into(),
            action: "send".into(),
            accent: true,
            listens: String::new(),
        };
        let mut children = vec![Node::from(send).id("send")];
        children.push(button(self.t("cancel"), "", "cancel").id("cancel"));
        children.push(button(self.t("attach"), "attachment", "attach").id("attach"));
        if !with_cc {
            children.push(button(self.t("cc_2"), "", "withCc").id("withCc"));
        }
        children.push(text(self.t("ctrl_enter_sends_esc_cancels"), TextSize::Small, "textFaint"));
        all.push(Kind::Line { gap: 1.5, align: Align::Center, wrap: true, children }.into());
        column(1.5, all).back("cancel")
    }
}

/// Splits a mail's text into the paragraphs that are shown.
pub fn paragraphs(body: &str) -> Vec<String> {
    let all: Vec<_> = body.split("\n\n").collect();
    all.chunks(all.len().div_ceil(PARAGRAPHS).max(1)).map(|some| some.join("\n\n")).collect()
}

fn icon(role: Role) -> &'static str {
    match role {
        Role::Inbox => "folderInbox",
        Role::Starred => "folderStarred",
        Role::Important => "folderImportant",
        Role::Sent => "folderSent",
        Role::Drafts => "folderDrafts",
        Role::All => "folderAll",
        Role::Junk => "folderJunk",
        Role::Trash => "folderTrash",
        Role::Own => "folder",
    }
}

/// Returns the size of a file as a text, such as "2.5 MB".
fn size_text(words: &Words, bytes: u64) -> String {
    let (key, number) = match bytes {
        0..1_000 => ("size_bytes", bytes.to_string()),
        1_000..1_000_000 => ("size_kilobytes", (bytes / 1_000).to_string()),
        _ => ("size_megabytes", words.number(bytes as f64 / 1e6, 1)),
    };
    words.t(key, &[("number", number.into())])
}

#[cfg(test)]
mod tests {
    use super::*;
    use ostrobar_protocol::message::Surroundings;

    #[test]
    fn sizes() {
        let sizes = |language: &str, locale: &str| {
            let surroundings =
                Surroundings { language: language.into(), locale: locale.into(), ..Default::default() };
            let words = ostrobar_pill::words(&surroundings);
            [12, 340_900, 2_500_000].map(|bytes| size_text(&words, bytes))
        };
        assert_eq!(sizes("en", "en_GB"), ["12 B", "340 kB", "2.5 MB"]);
        assert_eq!(sizes("fr", "fr_FR"), ["12 o", "340 ko", "2,5 Mo"]);
    }
}
