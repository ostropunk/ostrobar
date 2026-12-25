//! What the pill shows. The tab has the battery. The card has the phone and one of these: the list of
//! conversations, one conversation, or a new message.

use crate::{kde_connect::Phone, sms::Message};
use ostrobar_pill::{
    DateTimeFormat, Texts,
    elements::{
        TextField, bold_text, button, column, column_aligned, glyph, line, scrollable, small_wrapped_text,
        text,
    },
    texts::join_filled,
};
use ostrobar_protocol::{
    look::{Align, CardWidth, Color, TextSize},
    node::{Kind, Node},
    view::{Style, View},
};

/// The battery counts as low at this level or below, in percent.
const LOW_BATTERY_PERCENT: u8 = 15;
/// The greatest height of a list before it scrolls, in rows of text.
const MAX_LIST_ROWS: u16 = 18;
/// How much of the last message is shown in the list, in characters.
const MAX_PREVIEW_CHARS: usize = 160;

/// What the card shows.
pub enum CardPage<'a> {
    /// The list of conversations. `from` is the conversation that the user has just left.
    Conversations {
        conversations: &'a [Message],
        is_loading: bool,
        problem: Option<&'a str>,
        left_conversation: Option<i64>,
    },
    Conversation {
        names: &'a str,
        messages: &'a [Message],
        is_loading: bool,
        draft: &'a Draft,
    },
    NewMessage {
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
    pub initial_texts: (String, String),
    /// A number that is part of the fields' ids. It goes up for each new draft, so that the bar makes new
    /// fields.
    pub draft_number: u32,
}

impl Draft {
    pub fn is_empty(&self) -> bool {
        self.number.is_empty() && self.text.is_empty()
    }
}

pub struct ViewData<'a> {
    pub texts: &'a Texts,
    pub date_time_format: &'a DateTimeFormat,
    pub phone: &'a Phone,
    pub is_searching: bool,
    pub page: CardPage<'a>,
}

impl ViewData<'_> {
    fn t(&self, key: &str) -> String {
        self.texts.t(key, &[])
    }

    pub fn tab(&self) -> View {
        let phone = self.phone;
        let color = if phone.is_reachable { "text" } else { "textFaint" };
        let mut parts = vec![glyph("phone", TextSize::Body, color)];
        if let Some(battery) = phone.battery {
            let percent = self.texts.t("percent", &[("n", f64::from(battery).into())]);
            let color = match battery {
                _ if phone.is_charging => "success",
                ..=LOW_BATTERY_PERCENT => "error",
                _ => "text",
            };
            let charging_sign = if phone.is_charging { " ⚡" } else { "" };
            let spoken = if phone.is_charging {
                format!("{percent}, {}", self.t("charging"))
            } else {
                percent.clone()
            };
            parts.push(text(format!("{percent}{charging_sign}"), TextSize::Body, color).spoken(spoken));
        }
        View {
            root: line(1.0, parts),
            title: self.t("phone"),
            width: CardWidth::S,
            style: Style::Card,
            focus: None,
        }
    }

    pub fn card(&self) -> View {
        let phone = self.phone;
        let mut rows = Vec::new();
        let app_button = button("", "openExternal", "app").id("app").spoken(self.t("open_kde_connect"));
        if phone.is_reachable {
            let action_button =
                |key: &str, icon: &str, action: &str| button(self.t(key), icon, action).id(action);
            let children = vec![
                action_button("ring", "bell", "ring"),
                action_button("send_files", "attachment", "files"),
                action_button("send_clipboard", "clipboard", "clipboard"),
                app_button,
            ];
            rows.push(Kind::Line { gap: 1.5, align: Align::Center, wrap: true, children }.into());
            rows.extend(self.page_rows());
        } else {
            let reason_key = match () {
                () if phone.id.is_empty() => "no_phone_paired_with_kde_connect",
                () if self.is_searching => "looking_for_the_phone",
                () => "the_phone_isn_t_reachable_from",
            };
            rows.push(small_wrapped_text(self.t(reason_key), "textSoft").id("why").announce());
            let mut buttons = Vec::new();
            if !phone.id.is_empty() && !self.is_searching {
                buttons.push(button(self.t("search_again"), "refresh", "search").id("search"));
            }
            buttons.push(app_button);
            rows.push(line(1.5, buttons));
        }
        let title = if phone.name.is_empty() { self.t("phone") } else { phone.name.clone() };
        let focus = match &self.page {
            CardPage::Conversation { draft, .. } if phone.is_reachable => {
                Some(format!("text:{}", draft.draft_number))
            }
            CardPage::NewMessage { draft } if phone.is_reachable => {
                Some(format!("number:{}", draft.draft_number))
            }
            CardPage::Conversations { left_conversation: Some(conversation_id), .. }
                if phone.is_reachable =>
            {
                Some(format!("conversation:{conversation_id}"))
            }
            _ => None,
        };
        let root = column(2.0, rows);
        let root =
            if !matches!(self.page, CardPage::Conversations { .. }) { root.on_escape("back") } else { root };
        View { root, title, width: CardWidth::S, style: Style::Card, focus }
    }

    fn page_rows(&self) -> Vec<Node> {
        let heading_line = |title: String| {
            let back_button = button("", "chevronLeft", "back").id("back").spoken(self.t("back"));
            line(1.5, vec![back_button, bold_text(title, TextSize::Body, "text").grow()])
        };
        match &self.page {
            CardPage::Conversations { conversations, is_loading, problem, .. } => {
                let new_button = button(self.t("new"), "compose", "new").id("new");
                let top_line = line(1.5, vec![bold_text("SMS", TextSize::Body, "text").grow(), new_button]);
                let placeholder = match problem {
                    _ if *is_loading => self.t("loading"),
                    Some(problem) => (*problem).to_owned(),
                    None => self.t("no_messages"),
                };
                let conversation_list = if conversations.is_empty() {
                    let state = text(placeholder, TextSize::Small, "textFaint").id("state");
                    if *is_loading { state } else { state.announce() }
                } else {
                    let rows = conversations.iter().map(|message| self.conversation_row(message)).collect();
                    scrollable(MAX_LIST_ROWS, column(0.0, rows)).id("conversations")
                };
                vec![top_line, conversation_list]
            }
            CardPage::Conversation { names, messages, is_loading, draft } => {
                let message_list = if messages.is_empty() && *is_loading {
                    text(self.t("loading"), TextSize::Small, "textFaint").id("state")
                } else {
                    let rows = messages
                        .iter()
                        .enumerate()
                        .map(|(i, message)| self.message_bubble(i, message))
                        .collect();
                    let child = Box::new(column(1.5, rows));
                    Node::from(Kind::Scroll { rows: MAX_LIST_ROWS, end: true, child }).id("messages")
                };
                let placeholder = self.t("reply_enter_sends");
                vec![
                    heading_line((*names).into()),
                    message_list,
                    text_field("text", draft, &draft.initial_texts.1, placeholder, "send"),
                ]
            }
            CardPage::NewMessage { draft } => {
                let (number_placeholder, text_placeholder) =
                    (self.t("number_e_g_46_70_123"), self.t("message_enter_sends"));
                vec![
                    heading_line(self.t("new_message")),
                    text_field("number", draft, &draft.initial_texts.0, number_placeholder, "send"),
                    text_field("text", draft, &draft.initial_texts.1, text_placeholder, "send"),
                ]
            }
        }
    }

    fn conversation_row(&self, message: &Message) -> Node {
        let is_unread = !message.is_read && !message.is_from_user;
        let (names, time) = (message.names.join(", "), self.date_time_format.received_time(message.date));
        let preview: String = message
            .body
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .chars()
            .take(MAX_PREVIEW_CHARS)
            .collect();
        let preview = if message.is_from_user { format!("{}{preview}", self.t("you")) } else { preview };
        let name = if is_unread {
            bold_text(&names, TextSize::Body, "text")
        } else {
            text(&names, TextSize::Body, "text")
        };
        let mut top_parts = vec![name.grow(), text(&time, TextSize::Small, "textFaint")];
        if is_unread {
            top_parts.insert(0, text("●", TextSize::Tiny, "accent"));
        }
        let child = column(0.0, vec![line(1.0, top_parts), text(&preview, TextSize::Small, "textDim")]);
        let child = Kind::Frame { color: Some(Color::theme("clear")), padding: 1.0, child: Box::new(child) };
        let action = format!("conversation:{}", message.conversation_id);
        Node::from(Kind::Press { action: action.clone(), aside: None, child: Box::new(child.into()) })
            .id(action)
            .spoken(join_spoken(&[
                &names,
                &if is_unread { self.t("unread") } else { String::new() },
                &preview,
                &self.attachments_text(message),
                &time,
            ]))
    }

    /// Says how many files a message has. The text is empty if there are none.
    fn attachments_text(&self, message: &Message) -> String {
        match message.attachment_count {
            0 => String::new(),
            count => self.texts.t("attachments", &[("count", (count as f64).into())]),
        }
    }

    /// Builds a message. Those that the user wrote are on the right, in the accent colour.
    fn message_bubble(&self, index: usize, message: &Message) -> Node {
        let (align, background, color) = if message.is_from_user {
            (Align::End, "accent", "textOnAccent")
        } else {
            (Align::Start, "bgRaised", "text")
        };
        let body = Kind::Text {
            text: message.body.clone(),
            size: TextSize::Body,
            color: Some(Color::theme(color)),
            bold: false,
            wrap: true,
        };
        let mut parts = Vec::new();
        if !message.body.is_empty() || message.attachment_count == 0 {
            parts.push(body.into());
        }
        if message.attachment_count > 0 {
            parts.push(glyph("attachment", TextSize::Body, color));
        }
        let child = Box::new(line(1.0, parts));
        let bubble = Kind::Frame { color: Some(Color::theme(background)), padding: 2.0, child };
        let time = self.date_time_format.received_time(message.date);
        let sender =
            if message.is_from_user { self.t("you") } else { format!("{}: ", message.names.join(", ")) };
        let parts = vec![bubble.into(), text(&time, TextSize::Tiny, "textFaint")];
        let spoken_text = join_spoken(&[&message.body, &self.attachments_text(message), &time]);
        column_aligned(0.5, align, parts)
            .id(format!("message:{index}"))
            .spoken(format!("{sender}{spoken_text}"))
    }
}

/// Joins the parts that aren't empty, for a screen reader.
fn join_spoken(parts: &[&str]) -> String {
    join_filled(parts.iter().map(|part| part.trim()), ", ")
}

fn text_field(name: &str, draft: &Draft, initial_text: &str, placeholder: String, action: &str) -> Node {
    let field = TextField {
        placeholder,
        text: initial_text.into(),
        action: action.into(),
        edited: Some(name.into()),
        ..TextField::default()
    };
    Node::from(field).id(format!("{name}:{}", draft.draft_number))
}

#[cfg(test)]
mod tests {
    use super::*;
    use ostrobar_pill::load_texts;
    use ostrobar_protocol::message::Surroundings;

    #[test]
    fn the_tab_says_that_the_phone_charges() {
        let texts = load_texts(&Surroundings::default());
        let spoken_battery = |is_charging| {
            let phone = Phone { is_reachable: true, battery: Some(80), is_charging, ..Phone::default() };
            let page = CardPage::Conversations {
                conversations: &[],
                is_loading: false,
                problem: None,
                left_conversation: None,
            };
            let view_data = ViewData {
                texts: &texts,
                date_time_format: &DateTimeFormat::default(),
                phone: &phone,
                is_searching: false,
                page,
            };
            view_data.tab().root.children()[1].spoken.clone()
        };
        assert_eq!(spoken_battery(true).as_deref(), Some("80%, charging"));
        assert_eq!(spoken_battery(false).as_deref(), Some("80%"));
    }
}
