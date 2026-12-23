//! What the pill shows. The tab has the battery. The card has the phone and one of these: the list of
//! conversations, one conversation, or a new message.

use crate::{connect::Phone, sms::Message};
use ostrobar_pill::{
    Clock, Words,
    parts::{aligned, bold, button, column, glyph, line, scroll, small, text},
};
use ostrobar_protocol::{
    look::{Align, CardWidth, Color, TextSize},
    node::{Kind, Node},
    view::{Style, View},
};

/// The battery counts as low at this level or below, in percent.
const LOW: u8 = 15;
/// The greatest height of a list before it scrolls, in rows of text.
const ROWS: u16 = 18;
/// How much of the last message is shown in the list, in characters.
const BEGINNING: usize = 160;

/// What the card shows.
pub enum At<'a> {
    /// The list of conversations. `from` is the conversation that the user has just left.
    Threads {
        all: &'a [Message],
        loading: bool,
        error: Option<&'a str>,
        from: Option<i64>,
    },
    Thread {
        names: &'a str,
        all: &'a [Message],
        loading: bool,
        draft: &'a Draft,
    },
    New {
        draft: &'a Draft,
    },
}

/// A message that is being written.
#[derive(Debug, Clone, Default)]
pub struct Draft {
    pub number: String,
    pub text: String,
    /// The number and the text that the fields had when they were opened. What is typed after that is kept by
    /// the bar.
    pub opened: (String, String),
    /// A number that is part of the fields' ids. It goes up for each new draft, so that the bar makes new
    /// fields.
    pub round: u32,
}

pub struct Shown<'a> {
    pub words: &'a Words,
    pub clock: &'a Clock,
    pub phone: &'a Phone,
    pub searching: bool,
    pub at: At<'a>,
}

impl Shown<'_> {
    fn t(&self, key: &str) -> String {
        self.words.t(key, &[])
    }

    pub fn tab(&self) -> View {
        let phone = self.phone;
        let color = if phone.reachable { "text" } else { "textFaint" };
        let mut parts = vec![glyph("phone", TextSize::Body, color)];
        let mut said = vec![self.t("phone")];
        if let Some(battery) = phone.battery {
            let percent = self.words.t("percent", &[("n", f64::from(battery).into())]);
            let color = match battery {
                _ if phone.charging => "success",
                ..=LOW => "error",
                _ => "text",
            };
            let sign = if phone.charging { " ⚡" } else { "" };
            parts.push(text(format!("{percent}{sign}"), TextSize::Body, color));
            said.push(percent);
        }
        View {
            root: line(1.0, parts),
            name: said.join(", "),
            width: CardWidth::S,
            style: Style::Card,
            focus: None,
        }
    }

    pub fn card(&self) -> View {
        let phone = self.phone;
        let mut all = Vec::new();
        let app = button("", "openExternal", "app").id("app").spoken(self.t("open_kde_connect"));
        if phone.reachable {
            let action = |key: &str, icon: &str, action: &str| button(self.t(key), icon, action).id(action);
            let children = vec![
                action("ring", "bell", "ring"),
                action("send_files", "attachment", "files"),
                action("send_clipboard", "clipboard", "clipboard"),
                app,
            ];
            all.push(Kind::Line { gap: 1.5, align: Align::Center, wrap: true, children }.into());
            all.extend(self.messages());
        } else {
            let why = match () {
                () if phone.id.is_empty() => "no_phone_paired_with_kde_connect",
                () if self.searching => "looking_for_the_phone",
                () => "the_phone_isn_t_reachable_from",
            };
            all.push(small(self.t(why), "textSoft").id("why"));
            let mut ways = Vec::new();
            if !phone.id.is_empty() && !self.searching {
                ways.push(button(self.t("search_again"), "refresh", "search").id("search"));
            }
            ways.push(app);
            all.push(line(1.5, ways));
        }
        let name = if phone.name.is_empty() { self.t("phone") } else { phone.name.clone() };
        let focus = match &self.at {
            At::Thread { draft, .. } if phone.reachable => Some(format!("text:{}", draft.round)),
            At::New { draft } if phone.reachable => Some(format!("number:{}", draft.round)),
            At::Threads { from: Some(from), .. } if phone.reachable => Some(format!("thread:{from}")),
            _ => None,
        };
        let root = column(2.0, all);
        let root = if !matches!(self.at, At::Threads { .. }) { root.back("back") } else { root };
        View { root, name, width: CardWidth::S, style: Style::Card, focus }
    }

    fn messages(&self) -> Vec<Node> {
        let heading = |heading: String| {
            let back = button("", "chevronLeft", "back").id("back").spoken(self.t("back"));
            line(1.5, vec![back, bold(heading, TextSize::Body, "text").grow()])
        };
        match &self.at {
            At::Threads { all, loading, error, .. } => {
                let new = button(self.t("new"), "compose", "new").id("new");
                let top = line(1.5, vec![bold("SMS", TextSize::Body, "text").grow(), new]);
                let says = match error {
                    _ if *loading => self.t("loading"),
                    Some(error) => (*error).to_owned(),
                    None => self.t("no_messages"),
                };
                let list = if all.is_empty() {
                    text(says, TextSize::Small, "textFaint").id("state")
                } else {
                    let rows = all.iter().map(|one| self.thread(one)).collect();
                    scroll(ROWS, column(0.0, rows)).id("threads")
                };
                vec![top, list]
            }
            At::Thread { names, all, loading, draft } => {
                let list = if all.is_empty() && *loading {
                    text(self.t("loading"), TextSize::Small, "textFaint").id("state")
                } else {
                    let rows = all.iter().enumerate().map(|(i, one)| self.message(i, one)).collect();
                    let child = Box::new(column(1.5, rows));
                    Node::from(Kind::Scroll { rows: ROWS, end: true, child }).id("messages")
                };
                let reply = self.t("reply_enter_sends");
                vec![heading((*names).into()), list, field("text", draft, &draft.opened.1, reply, "send")]
            }
            At::New { draft } => {
                let (number, says) = (self.t("number_e_g_46_70_123"), self.t("message_enter_sends"));
                vec![
                    heading(self.t("new_message")),
                    field("number", draft, &draft.opened.0, number, "send"),
                    field("text", draft, &draft.opened.1, says, "send"),
                ]
            }
        }
    }

    fn thread(&self, one: &Message) -> Node {
        let unread = !one.read && !one.sent;
        let (names, time) = (one.names.join(", "), self.clock.when(one.date));
        let start: String =
            one.body.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(BEGINNING).collect();
        let start = if one.sent { format!("{}{start}", self.t("you")) } else { start };
        let name =
            if unread { bold(&names, TextSize::Body, "text") } else { text(&names, TextSize::Body, "text") };
        let mut top = vec![name.grow(), text(&time, TextSize::Small, "textFaint")];
        if unread {
            top.insert(0, text("●", TextSize::Tiny, "accent"));
        }
        let child = column(0.0, vec![line(1.0, top), text(&start, TextSize::Small, "textDim")]);
        let child = Kind::Frame { color: Some(Color::theme("clear")), padding: 1.0, child: Box::new(child) };
        let action = format!("thread:{}", one.thread);
        Node::from(Kind::Press { action: action.clone(), aside: None, child: Box::new(child.into()) })
            .id(action)
            .spoken([names, start, time].join(", "))
    }

    /// Builds a message. Those that the user wrote are on the right, in the accent colour.
    fn message(&self, i: usize, one: &Message) -> Node {
        let (align, ground, color) = if one.sent {
            (Align::End, "accent", "textOnAccent")
        } else {
            (Align::Start, "bgRaised", "text")
        };
        let says = Kind::Text {
            text: one.body.clone(),
            size: TextSize::Body,
            color: Some(Color::theme(color)),
            bold: false,
            wrap: true,
        };
        let mut parts = Vec::new();
        if !one.body.is_empty() || one.attachments == 0 {
            parts.push(says.into());
        }
        if one.attachments > 0 {
            parts.push(glyph("attachment", TextSize::Body, color));
        }
        let child = Box::new(line(1.0, parts));
        let bubble = Kind::Frame { color: Some(Color::theme(ground)), padding: 2.0, child };
        let time = self.clock.when(one.date);
        let from = if one.sent { self.t("you") } else { format!("{}: ", one.names.join(", ")) };
        let parts = vec![bubble.into(), text(&time, TextSize::Tiny, "textFaint")];
        aligned(0.5, align, parts).id(format!("message:{i}")).spoken(format!("{from}{}, {time}", one.body))
    }
}

fn field(what: &str, draft: &Draft, opened: &str, says: String, action: &str) -> Node {
    let field = Kind::TextField {
        label: String::new(),
        placeholder: says.clone(),
        text: opened.into(),
        action: action.into(),
        edited: Some(what.into()),
        icon: String::new(),
        picks: None,
        ready: false,
    };
    Node::from(field).id(format!("{what}:{}", draft.round)).spoken(says)
}
