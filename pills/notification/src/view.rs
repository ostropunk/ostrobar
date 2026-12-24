//! What the pill shows: the bell, the card with all notifications, and the popups.

use crate::note::{Note, Piece, cut, first};
use ostrobar_pill::{
    Clock, Words, now,
    parts::{button, column, glyph, line, line_aligned, scroll, small, text},
    today,
};
use ostrobar_protocol::{
    look::{Align, CardWidth, Color, TextSize},
    node::{Kind, Node, Run},
    view::{Style, View},
};

/// The most that is shown of a text in a popup, in characters and lines.
const POPUP: (usize, usize) = (300, 3);
/// The same for the list.
const LIST: (usize, usize) = (500, 5);
/// The most characters that are shown of a title.
const TITLE: usize = 100;
/// How many rows of text the list can have before it scrolls.
const ROWS: u16 = 20;
/// The most elements that the list can have. The oldest notifications are left out if there are more, because
/// a view can have at most 2000.
const PARTS: usize = 1_900;
const REPLY: &str = "reply field";

pub struct Look<'a> {
    pub words: &'a Words,
    pub clock: &'a Clock,
}

/// What the tab shows.
pub struct Bell<'a> {
    pub count: usize,
    /// How many notifications the bar's mode keeps out of the list.
    pub held: usize,
    pub quiet: bool,
    /// The name of another program that gets the notifications instead.
    pub other: Option<&'a str>,
}

/// Where a notification is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shown {
    List,
    Popup,
}

impl Look<'_> {
    fn t(&self, key: &str) -> String {
        self.words.t(key, &[])
    }

    pub fn tab(&self, bell: &Bell) -> View {
        let (icon, color) = match () {
            () if bell.other.is_some() => ("warning", "warning"),
            () if bell.quiet => ("bellOff", "text"),
            () if bell.count > 0 => ("bell", "warning"),
            () => ("bellNone", "text"),
        };
        let mut parts = vec![glyph(icon, TextSize::Body, color)];
        let mut said = vec![self.t("notifications")];
        said.extend(bell.other.map(|_| self.t("the_bell_gets_none")));
        said.push(bell.count.to_string());
        if bell.held > 0 {
            let held = [("count", bell.held.into())];
            said.push(self.words.t("notifications_held_until_the_mode_ends", &held));
        }
        said.extend(bell.quiet.then(|| self.t("do_not_disturb_2")));
        if bell.count > 0 {
            parts.push(text(bell.count.to_string(), TextSize::Body, "text"));
        }
        if bell.held > 0 {
            // A screen reader has already said this with the tab's name.
            parts.push(text("•", TextSize::Body, "warning").spoken(""));
        }
        let mut root = line(1.5, parts);
        if bell.quiet {
            root = Kind::Frame { color: Some(Color::theme("muted")), padding: 0.0, child: Box::new(root) }
                .into();
        }
        view(root, said.join(", "), None)
    }

    pub fn card(&self, bell: &Bell, notes: &[&Note], replying: Option<i64>) -> View {
        let icon = if bell.quiet { "bellOff" } else { "bell" };
        let quiet = Kind::Chip {
            plain: false,
            label: self.t("do_not_disturb"),
            icon: icon.into(),
            on: bell.quiet,
            action: "dnd".into(),
        };
        let mut top = vec![Node::from(quiet).id("dnd")];
        if bell.count > 0 {
            top.push(button(self.t("clear_all"), "trash", "clear").id("clear"));
        }
        let mut all = vec![line(1.5, top)];
        if let Some(name) = bell.other {
            all.push(small(self.words.t("other_daemon", &[("name", name.into())]), "text").id("other"));
        } else if notes.is_empty() {
            all.push(small(self.t("no_notifications"), "textFaint"));
        }
        let mut parts = 0;
        let mut rows = Vec::new();
        for note in notes {
            let row = self.note(note, Shown::List, replying == Some(note.id));
            let child = Box::new(row);
            let row = Node::from(Kind::Frame { color: None, padding: 2.0, child });
            parts += count(&row);
            if parts > PARTS {
                break;
            }
            rows.push(row.id(format!("note:{}", note.id)));
        }
        if !rows.is_empty() {
            let list = scroll(ROWS, column(1.5, rows));
            all.push(list.id("list"));
        }
        let focus = replying.filter(|id| notes.iter().any(|note| note.id == *id)).map(|_| REPLY.into());
        view(column(2.0, all), self.t("notifications"), focus)
    }

    pub fn popup(&self, note: &Note, replying: bool) -> View {
        let mut view = view(self.note(note, Shown::Popup, replying), self.said(note), None);
        view.focus = replying.then(|| REPLY.into());
        view
    }

    /// Creates a button that says how many more notifications there are. Returns `None` if there are none.
    pub fn more(&self, count: usize) -> Option<Node> {
        let says = self.words.t("more_notifications", &[("count", (count as f64).into())]);
        (count > 0).then(|| button(format!("+{count}"), "", "more").id("more").spoken(says))
    }

    /// Returns what a screen reader says when the notification comes.
    pub fn said(&self, note: &Note) -> String {
        let app = if note.app.is_empty() { "?" } else { &note.app };
        let about = [("clean", app.into()), ("clean2", cut(&note.title, TITLE, 1).as_str().into())];
        let from = self.words.t("notification_from", &about);
        if note.body.is_empty() { from } else { format!("{from}. {}", cut(&note.body, POPUP.0, POPUP.1)) }
    }

    fn time(&self, note: &Note) -> String {
        let minutes = (now() - note.time) / 60_000;
        match minutes {
            ..1 => self.t("now"),
            1..60 => self.words.t("min_short", &[("count", (minutes as f64).into())]),
            _ => self.came(note),
        }
    }

    /// Returns the time when the notification came, with the date if it wasn't today.
    fn came(&self, note: &Note) -> String {
        let time = self.clock.time(note.time);
        if today(note.time) == today(now()) {
            time
        } else {
            format!("{} {time}", self.clock.short_date(note.time))
        }
    }

    fn note(&self, note: &Note, at: Shown, replying: bool) -> Node {
        let (id, gone) = (note.id, note.live.gone);
        let color = |color| if gone { "textFaint" } else { color };
        let mut app = if note.app.is_empty() { "?".into() } else { note.app.clone() };
        if !note.live.also.is_empty() {
            let also = note.live.also.join(", ");
            app = format!("{app} · {}", self.words.t("also_from", &[("also", also.as_str().into())]));
        }
        let time = if gone { self.t("closed") } else { self.time(note) };
        let mut top = Vec::new();
        if note.is_critical() {
            top.push(glyph("warning", TextSize::Tiny, color("error")));
        }
        top.push(text(app.clone(), TextSize::Tiny, color("textDim")).grow());
        top.push(text(time.clone(), TextSize::Tiny, "textFaint"));
        let mut words = vec![line(1.5, top)];
        if !note.title.is_empty() {
            let runs = vec![Run { text: cut(&note.title, TITLE, 2), bold: true, ..Run::default() }];
            let color = color(if note.is_critical() { "error" } else { "text" });
            words.push(rich(runs, TextSize::Body, color, 2));
        }
        let (longest, lines) = if at == Shown::Popup { POPUP } else { LIST };
        if !note.body.is_empty() {
            let run = |(i, piece): (usize, Piece)| Run {
                text: piece.text,
                bold: piece.bold,
                italic: piece.italic,
                underlined: piece.underlined,
                action: piece.link.filter(|_| !gone).map(|_| format!("link:{id}:{i}")),
                hint: String::new(),
            };
            let runs = first(&note.pieces, longest).into_iter().enumerate().map(run).collect();
            words.push(rich(runs, TextSize::Small, color("textSoft"), lines as u16));
        }
        let (title, body) = (cut(&note.title, TITLE, 2), cut(&note.body, longest, lines));
        let app_icon = [&note.icon, &note.entry, &note.app].into_iter().find(|name| !name.is_empty());
        let picture = Kind::Avatar {
            picture: note.picture.clone(),
            app: app_icon.cloned().unwrap_or_default(),
            icon: "bell".into(),
            faint: gone,
        };
        let content = line(2.0, vec![picture.into(), column(0.5, words).grow()]);
        // A notification without a title is known by its text.
        let (title, body) = if title.is_empty() { (body, String::new()) } else { (title, body) };
        if gone {
            return content.spoken(said(&[&app, &title, &time])).details(body);
        }
        let press = Kind::Press {
            action: format!("open:{id}"),
            aside: Some(format!("dismiss:{id}")),
            child: Box::new(content),
        };
        // "5 min" would be read again every minute, so a screen reader gets the time of day.
        let details = said(&[&body, &self.came(note)]);
        let press = Node::from(press).id(format!("open:{id}")).spoken(said(&[&app, &title])).details(details);
        let close = button("", "dismiss", &format!("dismiss:{id}")).id(format!("dismiss:{id}"));
        let close =
            close.spoken(format!("{}: {}", self.t("close"), if title.is_empty() { &app } else { &title }));
        let top = line_aligned(1.0, Align::Start, vec![press.grow(), close]);
        let under = if replying { Some(self.field(note)) } else { self.buttons(note, at) };
        column(1.5, std::iter::once(top).chain(under).collect())
    }

    /// Creates the field for an answer. Enter sends it, and Esc cancels.
    fn field(&self, note: &Note) -> Node {
        let says = note.live.reply.clone().filter(|says| !says.is_empty());
        let says = says.unwrap_or_else(|| {
            self.words.t("reply_to", &[("n", cut(&note.title, TITLE, 1).as_str().into())])
        });
        let field = Kind::TextField {
            label: String::new(),
            placeholder: says.clone(),
            text: String::new(),
            action: format!("send:{}", note.id),
            edited: None,
            icon: String::new(),
            picks: None,
            ready: false,
        };
        Node::from(field).id(REPLY).spoken(says).back("cancel")
    }

    fn buttons(&self, note: &Note, at: Shown) -> Option<Node> {
        let id = note.id;
        let mut all = Vec::new();
        if note.live.reply.is_some() || note.pastes() {
            let action = if at == Shown::Popup { "answer" } else { "reply" };
            all.push(button(self.t("reply"), "reply", &format!("{action}:{id}")));
            all.push(button(self.t("open"), "openExternal", &format!("open:{id}")));
        }
        let own = note.live.actions.iter().enumerate();
        let own = own.filter(|(_, (name, says))| name != "default" && !says.trim().is_empty());
        all.extend(own.map(|(i, (_, says))| button(cut(says, 40, 1), "", &format!("use:{id}:{i}"))));
        let named = all.into_iter().enumerate().map(|(i, one)| one.id(format!("button:{id}:{i}")));
        let all: Vec<_> = named.collect();
        (!all.is_empty())
            .then(|| Kind::Line { gap: 1.5, align: Align::Start, wrap: true, children: all }.into())
    }
}

fn rich(runs: Vec<Run>, size: TextSize, color: &str, lines: u16) -> Node {
    Kind::Rich { runs, size, color: Some(Color::theme(color)), lines: Some(lines) }.into()
}

/// Joins what a screen reader says, without the parts that are empty.
fn said(parts: &[&str]) -> String {
    parts.iter().copied().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(", ")
}

fn count(node: &Node) -> usize {
    1 + node.children().iter().map(count).sum::<usize>()
}

fn view(root: Node, name: String, focus: Option<String>) -> View {
    View { root, name, width: CardWidth::S, style: Style::Card, focus }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;
    use ostrobar_pill::{Settings, words};
    use ostrobar_protocol::message::Surroundings;

    #[test]
    fn what_is_said_of_a_notification() {
        let surroundings = Surroundings { language: "en".into(), ..Surroundings::default() };
        let (words, clock) = (words(&surroundings), Clock::new(&surroundings, &Settings::new()));
        let look = Look { words: &words, clock: &clock };
        let (app, title, body) = ("Mail".into(), "Anna".into(), "Lunch?".into());
        let mut note = Note { id: 1, app, title, body, time: now(), ..Note::default() };
        let said = |note: &Note, id: &str| {
            let shown = look.note(note, Shown::List, false);
            let one = shown.find(id).unwrap().clone();
            (one.spoken.unwrap(), one.details)
        };
        let time = clock.time(note.time);
        assert_eq!(said(&note, "open:1"), ("Mail, Anna".into(), Some(format!("Lunch?, {time}"))));
        assert_eq!(said(&note, "dismiss:1").0, "Close: Anna");
        note.title.clear();
        assert_eq!(said(&note, "open:1"), ("Mail, Lunch?".into(), Some(time)));
        note.live.gone = true;
        assert_eq!(look.note(&note, Shown::List, false).spoken.unwrap(), "Mail, Lunch?, closed");
    }
}
