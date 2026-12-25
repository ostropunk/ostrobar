//! What the pill shows: the bell, the card with all notifications, and the popups.

use crate::notification::{Notification, TextPiece, first_pieces, shorten};
use ostrobar_pill::{
    DateTimeFormat, Texts, date_of,
    elements::{TextField, button, column, glyph, line, line_aligned, scrollable, small_wrapped_text, text},
    now,
    texts::join_filled,
};
use ostrobar_protocol::{
    look::{Align, CardWidth, Color, TextSize},
    node::{Kind, Node, TextRun},
    view::{Style, View},
};

/// The most that is shown of a text in a popup, in characters and lines.
const POPUP_TEXT_LIMITS: (usize, usize) = (300, 3);
/// The same for the list.
const LIST_TEXT_LIMITS: (usize, usize) = (500, 5);
/// The most characters that are shown of a title.
const MAX_TITLE_CHARACTERS: usize = 100;
/// How many rows of text the list can have before it scrolls.
const LIST_ROWS: u16 = 20;
/// The most elements that the list can have. The oldest notifications are left out if there are more, because
/// a view can have at most 2000.
const MAX_LIST_NODES: usize = 1_900;
const REPLY_FIELD_ID: &str = "reply field";

pub struct ViewBuilder<'a> {
    pub texts: &'a Texts,
    pub date_time_format: &'a DateTimeFormat,
}

/// What the tab shows.
pub struct BellState<'a> {
    pub notification_count: usize,
    /// How many notifications the bar's mode keeps out of the list.
    pub held_count: usize,
    pub is_do_not_disturb_on: bool,
    /// The name of another program that gets the notifications instead.
    pub other_server: Option<&'a str>,
}

/// Where a notification is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotificationPlace {
    List,
    Popup,
}

impl ViewBuilder<'_> {
    fn t(&self, key: &str) -> String {
        self.texts.t(key, &[])
    }

    pub fn tab(&self, bell: &BellState) -> View {
        let (icon, color) = match () {
            () if bell.other_server.is_some() => ("warning", "warning"),
            () if bell.is_do_not_disturb_on => ("bellOff", "text"),
            () if bell.notification_count > 0 => ("bell", "warning"),
            () => ("bellNone", "text"),
        };
        let mut children = vec![glyph(icon, TextSize::Body, color)];
        let mut spoken_parts = vec![self.t("notifications")];
        spoken_parts.extend(bell.other_server.map(|_| self.t("the_bell_gets_none")));
        spoken_parts.push(bell.notification_count.to_string());
        if bell.held_count > 0 {
            let text_values = [("count", bell.held_count.into())];
            spoken_parts.push(self.texts.t("notifications_held_until_the_mode_ends", &text_values));
        }
        spoken_parts.extend(bell.is_do_not_disturb_on.then(|| self.t("spoken_do_not_disturb")));
        if bell.notification_count > 0 {
            children.push(text(bell.notification_count.to_string(), TextSize::Body, "text"));
        }
        if bell.held_count > 0 {
            // A screen reader has already said this with the tab's name.
            children.push(text("•", TextSize::Body, "warning").spoken(""));
        }
        let mut root = line(1.5, children);
        if bell.is_do_not_disturb_on {
            root = Kind::Frame { color: Some(Color::theme("muted")), padding: 0.0, child: Box::new(root) }
                .into();
        }
        new_view(root, spoken_parts.join(", "), None)
    }

    pub fn card(&self, bell: &BellState, notifications: &[&Notification], reply_id: Option<i64>) -> View {
        let icon = if bell.is_do_not_disturb_on { "bellOff" } else { "bell" };
        let do_not_disturb_chip = Kind::Chip {
            plain: false,
            label: self.t("do_not_disturb"),
            icon: icon.into(),
            on: bell.is_do_not_disturb_on,
            action: "doNotDisturb".into(),
        };
        let mut top_line = vec![Node::from(do_not_disturb_chip).id("doNotDisturb")];
        if bell.notification_count > 0 {
            top_line.push(button(self.t("clear_all"), "trash", "clear").id("clear"));
        }
        let mut children = vec![line(1.5, top_line)];
        if let Some(name) = bell.other_server {
            children.push(
                small_wrapped_text(self.texts.t("other_daemon", &[("name", name.into())]), "text")
                    .id("other"),
            );
        } else if notifications.is_empty() {
            children.push(small_wrapped_text(self.t("no_notifications"), "textFaint"));
        }
        let mut node_count = 0;
        let mut rows = Vec::new();
        for notification in notifications {
            let row = self.notification_node(
                notification,
                NotificationPlace::List,
                reply_id == Some(notification.id),
            );
            let child = Box::new(row);
            let row = Node::from(Kind::Frame { color: None, padding: 2.0, child });
            node_count += count_nodes(&row);
            if node_count > MAX_LIST_NODES {
                break;
            }
            rows.push(row.id(format!("notification:{}", notification.id)));
        }
        if !rows.is_empty() {
            let list = scrollable(LIST_ROWS, column(1.5, rows));
            children.push(list.id("list"));
        }
        let focus = reply_id
            .filter(|id| notifications.iter().any(|notification| notification.id == *id))
            .map(|_| REPLY_FIELD_ID.into());
        new_view(column(2.0, children), self.t("notifications"), focus)
    }

    pub fn popup(&self, notification: &Notification, replying: bool) -> View {
        let mut popup_view = new_view(
            self.notification_node(notification, NotificationPlace::Popup, replying),
            self.announcement(notification),
            None,
        );
        popup_view.focus = replying.then(|| REPLY_FIELD_ID.into());
        popup_view
    }

    /// Creates a button that says how many more notifications there are. Returns `None` if there are none.
    pub fn more_button(&self, count: usize) -> Option<Node> {
        let spoken = self.texts.t("more_notifications", &[("count", (count as f64).into())]);
        (count > 0).then(|| button(format!("+{count}"), "", "more").id("more").spoken(spoken))
    }

    /// Returns what a screen reader says when the notification comes.
    pub fn announcement(&self, notification: &Notification) -> String {
        let app = if notification.app.is_empty() { "?" } else { &notification.app };
        let text_values = [
            ("app", app.into()),
            ("title", shorten(&notification.title, MAX_TITLE_CHARACTERS, 1).as_str().into()),
        ];
        let sender_text = self.texts.t("notification_from", &text_values);
        if notification.body.is_empty() {
            sender_text
        } else {
            format!(
                "{sender_text}. {}",
                shorten(&notification.body, POPUP_TEXT_LIMITS.0, POPUP_TEXT_LIMITS.1)
            )
        }
    }

    fn age_text(&self, notification: &Notification) -> String {
        let minutes = (now() - notification.time) / 60_000;
        match minutes {
            ..1 => self.t("now"),
            1..60 => self.texts.t("min_short", &[("count", (minutes as f64).into())]),
            _ => self.arrival_text(notification),
        }
    }

    /// Returns the time when the notification came, with the date if it wasn't today.
    fn arrival_text(&self, notification: &Notification) -> String {
        let time_text = self.date_time_format.time(notification.time);
        if date_of(notification.time) == date_of(now()) {
            time_text
        } else {
            format!("{} {time_text}", self.date_time_format.date_without_year_at(notification.time))
        }
    }

    fn notification_node(
        &self,
        notification: &Notification,
        notification_place: NotificationPlace,
        replying: bool,
    ) -> Node {
        let (id, is_removed) = (notification.id, notification.live.is_removed);
        let color_unless_removed = |color| if is_removed { "textFaint" } else { color };
        let mut app_text = if notification.app.is_empty() { "?".into() } else { notification.app.clone() };
        if !notification.live.other_apps.is_empty() {
            let other_apps = notification.live.other_apps.join(", ");
            app_text = format!(
                "{app_text} · {}",
                self.texts.t("also_from", &[("also", other_apps.as_str().into())])
            );
        }
        let time_text = if is_removed { self.t("closed") } else { self.age_text(notification) };
        let mut top_line = Vec::new();
        if notification.is_critical() {
            top_line.push(glyph("warning", TextSize::Tiny, color_unless_removed("error")));
        }
        top_line.push(text(app_text.clone(), TextSize::Tiny, color_unless_removed("textDim")).grow());
        top_line.push(text(time_text.clone(), TextSize::Tiny, "textFaint"));
        let mut text_rows = vec![line(1.5, top_line)];
        if !notification.title.is_empty() {
            let runs = vec![TextRun {
                text: shorten(&notification.title, MAX_TITLE_CHARACTERS, 2),
                bold: true,
                ..TextRun::default()
            }];
            let color = color_unless_removed(if notification.is_critical() { "error" } else { "text" });
            text_rows.push(rich_text(runs, TextSize::Body, color, 2));
        }
        let (max_characters, max_lines) =
            if notification_place == NotificationPlace::Popup { POPUP_TEXT_LIMITS } else { LIST_TEXT_LIMITS };
        if !notification.body.is_empty() {
            let new_run = |(index, piece): (usize, TextPiece)| TextRun {
                text: piece.text,
                bold: piece.bold,
                italic: piece.italic,
                underlined: piece.underlined,
                action: piece.link.filter(|_| !is_removed).map(|_| format!("link:{id}:{index}")),
                hint: String::new(),
            };
            let runs = first_pieces(&notification.pieces, max_characters)
                .into_iter()
                .enumerate()
                .map(new_run)
                .collect();
            text_rows.push(rich_text(
                runs,
                TextSize::Small,
                color_unless_removed("textSoft"),
                max_lines as u16,
            ));
        }
        let (title, body) = (
            shorten(&notification.title, MAX_TITLE_CHARACTERS, 2),
            shorten(&notification.body, max_characters, max_lines),
        );
        let app_icon = [&notification.icon, &notification.entry, &notification.app]
            .into_iter()
            .find(|name| !name.is_empty());
        let picture = Kind::Avatar {
            picture: notification.picture.clone(),
            app: app_icon.cloned().unwrap_or_default(),
            icon: "bell".into(),
            faint: is_removed,
        };
        let content = line(2.0, vec![picture.into(), column(0.5, text_rows).grow()]);
        // A notification without a title is known by its text.
        let (spoken_title, spoken_body) =
            if title.is_empty() { (body, String::new()) } else { (title, body) };
        if is_removed {
            return content
                .spoken(join_filled([&app_text, &spoken_title, &time_text], ", "))
                .spoken_details(spoken_body);
        }
        let pressable_notification = Kind::Press {
            action: format!("open:{id}"),
            aside: Some(format!("dismiss:{id}")),
            child: Box::new(content),
        };
        // "5 min" would be read again every minute, so a screen reader gets the time of day.
        let spoken_details = join_filled([&spoken_body, &self.arrival_text(notification)], ", ");
        let pressable_notification = Node::from(pressable_notification)
            .id(format!("open:{id}"))
            .spoken(join_filled([&app_text, &spoken_title], ", "))
            .spoken_details(spoken_details);
        let close_button = button("", "dismiss", &format!("dismiss:{id}")).id(format!("dismiss:{id}"));
        let close_button = close_button.spoken(format!(
            "{}: {}",
            self.t("close"),
            if spoken_title.is_empty() { &app_text } else { &spoken_title }
        ));
        let top_row = line_aligned(1.0, Align::Start, vec![pressable_notification.grow(), close_button]);
        let bottom_row = if replying {
            Some(self.reply_node(notification))
        } else {
            self.button_line(notification, notification_place)
        };
        column(1.5, std::iter::once(top_row).chain(bottom_row).collect())
    }

    /// Creates the field for an answer. Enter sends it, and Esc cancels.
    fn reply_node(&self, notification: &Notification) -> Node {
        let placeholder =
            notification.live.reply_placeholder.clone().filter(|placeholder| !placeholder.is_empty());
        let placeholder = placeholder.unwrap_or_else(|| {
            self.texts.t(
                "reply_to",
                &[("n", shorten(&notification.title, MAX_TITLE_CHARACTERS, 1).as_str().into())],
            )
        });
        let field =
            TextField { placeholder, action: format!("send:{}", notification.id), ..TextField::default() };
        Node::from(field).id(REPLY_FIELD_ID).on_escape("cancel")
    }

    fn button_line(
        &self,
        notification: &Notification,
        notification_place: NotificationPlace,
    ) -> Option<Node> {
        let id = notification.id;
        let mut buttons = Vec::new();
        if notification.live.reply_placeholder.is_some() || notification.needs_paste() {
            let action = if notification_place == NotificationPlace::Popup { "answer" } else { "reply" };
            buttons.push(button(self.t("reply"), "reply", &format!("{action}:{id}")));
            buttons.push(button(self.t("open"), "openExternal", &format!("open:{id}")));
        }
        let app_actions = notification.live.actions.iter().enumerate();
        let app_actions =
            app_actions.filter(|(_, (name, label))| name != "default" && !label.trim().is_empty());
        buttons.extend(
            app_actions
                .map(|(index, (_, label))| button(shorten(label, 40, 1), "", &format!("use:{id}:{index}"))),
        );
        let buttons_with_ids =
            buttons.into_iter().enumerate().map(|(index, button)| button.id(format!("button:{id}:{index}")));
        let buttons: Vec<_> = buttons_with_ids.collect();
        (!buttons.is_empty())
            .then(|| Kind::Line { gap: 1.5, align: Align::Start, wrap: true, children: buttons }.into())
    }
}

fn rich_text(runs: Vec<TextRun>, size: TextSize, color: &str, max_lines: u16) -> Node {
    Kind::Rich { runs, size, color: Some(Color::theme(color)), lines: Some(max_lines) }.into()
}

fn count_nodes(node: &Node) -> usize {
    1 + node.children().iter().map(count_nodes).sum::<usize>()
}

fn new_view(root: Node, title: String, focus: Option<String>) -> View {
    View { root, title, width: CardWidth::S, style: Style::Card, focus }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;
    use ostrobar_pill::{Settings, load_texts};
    use ostrobar_protocol::message::Surroundings;

    #[test]
    fn screen_readers_get_the_right_texts() {
        let surroundings = Surroundings { language: "en".into(), ..Surroundings::default() };
        let (texts, date_time_format) =
            (load_texts(&surroundings), DateTimeFormat::new(&surroundings, &Settings::new()));
        let view_builder = ViewBuilder { texts: &texts, date_time_format: &date_time_format };
        let (app, title, body) = ("Mail".into(), "Anna".into(), "Lunch?".into());
        let mut notification =
            Notification { id: 1, app, title, body, time: now(), ..Notification::default() };
        let spoken_texts = |notification: &Notification, id: &str| {
            let notification_node =
                view_builder.notification_node(notification, NotificationPlace::List, false);
            let node = notification_node.find(id).unwrap().clone();
            (node.spoken.unwrap(), node.spoken_details)
        };
        let time = date_time_format.time(notification.time);
        assert_eq!(
            spoken_texts(&notification, "open:1"),
            ("Mail, Anna".into(), Some(format!("Lunch?, {time}")))
        );
        assert_eq!(spoken_texts(&notification, "dismiss:1").0, "Close: Anna");
        notification.title.clear();
        assert_eq!(spoken_texts(&notification, "open:1"), ("Mail, Lunch?".into(), Some(time)));
        notification.live.is_removed = true;
        assert_eq!(
            view_builder.notification_node(&notification, NotificationPlace::List, false).spoken.unwrap(),
            "Mail, Lunch?, closed"
        );
    }
}
