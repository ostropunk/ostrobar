//! A notification, and how its text is read.

use crate::mode::Back;
use ostrobar_pill::now;
use serde::{Deserialize, Serialize};

/// If two apps tell the same news within this time, it is shown as one notification. In milliseconds.
const SAME: i64 = 600_000;

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Note {
    /// The number that the app knows the notification by. It is below 0 for one from before a restart, which
    /// its app no longer knows.
    pub id: i64,
    /// When the notification came, in milliseconds since 1970.
    pub time: i64,
    pub app: String,
    /// The name of the app's desktop entry.
    pub entry: String,
    /// The app's icon, as a name or a path.
    pub icon: String,
    /// The notification's own picture, such as a face or a cover. It is a path or the name of an icon.
    pub picture: String,
    pub title: String,
    /// The text without its markup.
    pub body: String,
    /// The same text in pieces that also say how each one looks.
    pub pieces: Vec<Piece>,
    pub urgency: Urgency,
    /// Another pill shows the notification, so it isn't in the list here.
    pub elsewhere: bool,
    #[serde(skip)]
    pub live: Live,
}

/// What is only of use as long as the app knows the notification. It isn't saved.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Live {
    /// The buttons. Each has the name of its action and the text on it.
    pub actions: Vec<(String, String)>,
    /// The text in the empty answer field. It is `None` if the app can't take an answer.
    pub reply: Option<String>,
    /// The notification stays when one of its buttons is used.
    pub resident: bool,
    /// The notification isn't kept when its popup has gone.
    pub transient: bool,
    /// The name on the bus of the program that sent the notification. `processes` are its process and the
    /// parents of that.
    pub sender: String,
    pub processes: Vec<u32>,
    /// Other apps that had the same news.
    pub also: Vec<String>,
    /// The number of another notification with the same news. This one isn't shown then.
    pub twin_of: Option<i64>,
    /// The notification has been removed, but an open card still shows it.
    pub gone: bool,
    /// The user wants nothing to be saved, but the app still shows this notification.
    pub unkept: bool,
    /// What the bar's mode keeps back of this notification until the mode ends.
    pub back: Back,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Piece {
    pub text: String,
    pub bold: bool,
    pub italic: bool,
    pub underlined: bool,
    /// The address, if the text is a link.
    pub link: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Urgency {
    Low,
    #[default]
    Normal,
    Critical,
}

impl Urgency {
    pub fn word(self) -> &'static str {
        match self {
            Self::Low => "low",
            Self::Normal => "normal",
            Self::Critical => "critical",
        }
    }
}

impl Note {
    pub fn is_critical(&self) -> bool {
        self.urgency == Urgency::Critical
    }

    /// Whether the app does something when the notification itself is clicked.
    pub fn default_action(&self) -> bool {
        self.live.actions.iter().any(|(name, _)| name == "default")
    }

    /// Returns what the app's windows are probably called.
    pub fn app_id(&self) -> String {
        if self.entry.is_empty() { &self.app } else { &self.entry }.to_lowercase()
    }

    /// Whether an answer has to be pasted into the app's window. Signal can't take an answer directly here,
    /// so the text is pasted into the conversation, which the default action opens.
    pub fn pastes(&self) -> bool {
        self.live.reply.is_none()
            && self.default_action()
            && [self.app_id(), self.app.to_lowercase()].iter().any(|a| a == "signal" || a == "signal-desktop")
    }

    /// Finds a recent notification with the same news as this one.
    pub fn twin<'a>(&self, all: impl IntoIterator<Item = &'a Self>) -> Option<&'a Self> {
        let mine = self.news();
        let same = |other: &&Self| {
            other.id != self.id
                && other.live.twin_of.is_none()
                && now() - other.time < SAME
                && other.news().iter().any(|news| mine.contains(news))
        };
        all.into_iter().find(same)
    }

    /// Returns the title, which is who it is from, together with the first line of the text. Another
    /// notification with the same pair has the same news.
    ///
    /// There can be several pairs, because a phone writes its notifications in other ways. The name of the
    /// app can come first in the title, such as "Gmail: Anna". The app can also be the title, with the sender
    /// in the text, such as "Signal" and "Anna: Hi". A conversation's earlier messages can then come before
    /// the new one.
    fn news(&self) -> Vec<(String, String)> {
        let heard = |text: &str| {
            let text: String = text.chars().filter(|c| !is_direction(*c)).collect();
            text.to_lowercase().split_whitespace().collect::<Vec<_>>().join(" ")
        };
        let title = heard(&self.title);
        let lines: Vec<String> = self.body.lines().map(heard).filter(|line| !line.is_empty()).collect();
        let Some(first) = lines.first().filter(|_| !title.is_empty()) else { return Vec::new() };
        let mut all = vec![(title.clone(), first.clone())];
        let named = |text: &str, longest| {
            let (name, rest) = text.split_once(':')?;
            let short = (1..=longest).contains(&name.chars().count());
            short.then(|| (name.trim().to_owned(), rest.trim().to_owned()))
        };
        if let Some((_, from)) = named(&title, 30).filter(|(_, from)| !from.is_empty()) {
            all.push((from, first.clone()));
        }
        if let Some((from, said)) = named(first, 40) {
            let said: Vec<_> = std::iter::once(said).chain(lines[1..].iter().cloned()).collect();
            let said: Vec<_> = said.into_iter().filter(|line| !line.is_empty()).collect();
            all.extend(
                [said.first(), said.last()].into_iter().flatten().map(|one| (from.clone(), one.clone())),
            );
        }
        all
    }
}

/// Whether the character only sets the direction of the text. Phones put such characters around names.
fn is_direction(c: char) -> bool {
    matches!(c, '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
}

/// Splits a text with markup into pieces.
pub fn pieces(said: &str) -> Vec<Piece> {
    let mut all = vec![Piece::default()];
    let mut rest = said;
    while let Some(i) = rest.find(['<', '&']) {
        add(&mut all, &rest[..i]);
        rest = &rest[i..];
        let taken = if rest.starts_with('&') {
            let (shown, taken) = entity(rest);
            add(&mut all, shown.encode_utf8(&mut [0; 4]));
            taken
        } else if let Some((tag, taken)) = tag(rest) {
            let ends = tag.starts_with('/');
            let name = tag.split(|c: char| c.is_whitespace() || c == '/').find(|part| !part.is_empty());
            let mut next = Piece { text: String::new(), ..all.last().cloned().unwrap_or_default() };
            match name.unwrap_or_default().to_lowercase().as_str() {
                "b" | "strong" => next.bold = !ends,
                "i" | "em" => next.italic = !ends,
                "u" => next.underlined = !ends,
                "a" => next.link = if ends { None } else { href(tag) },
                "br" => next.text = "\n".into(),
                "p" if ends => next.text = "\n".into(),
                _ => {}
            }
            all.push(next);
            taken
        } else {
            add(&mut all, "<");
            1
        };
        rest = &rest[taken..];
    }
    add(&mut all, rest);
    tidy(all)
}

fn add(all: &mut [Piece], text: &str) {
    if let Some(last) = all.last_mut() {
        last.text.push_str(text);
    }
}

/// Removes empty pieces and white space around the whole text, and joins pieces that look the same.
fn tidy(all: Vec<Piece>) -> Vec<Piece> {
    let mut tidy: Vec<Piece> = Vec::new();
    for piece in all.into_iter().filter(|piece| !piece.text.is_empty()) {
        match tidy.last_mut().filter(|last| Piece { text: piece.text.clone(), ..(*last).clone() } == piece) {
            Some(last) => last.text.push_str(&piece.text),
            None => tidy.push(piece),
        }
    }
    if let Some(first) = tidy.first_mut() {
        first.text = first.text.trim_start().into();
    }
    if let Some(last) = tidy.last_mut() {
        last.text.truncate(last.text.trim_end().len());
    }
    tidy.retain(|piece| !piece.text.is_empty());
    tidy
}

pub fn plain(pieces: &[Piece]) -> String {
    pieces.iter().map(|piece| piece.text.as_str()).collect()
}

/// Returns the first pieces, with no more than `longest` characters in total.
pub fn first(pieces: &[Piece], longest: usize) -> Vec<Piece> {
    let mut left = longest;
    let mut all = Vec::new();
    for piece in pieces {
        let text: String = piece.text.chars().take(left).collect();
        left -= text.chars().count();
        all.push(Piece { text, ..piece.clone() });
        if left == 0 {
            break;
        }
    }
    all
}

/// Returns what is between < and >, and the length of the tag including them. Returns `None` if it is only a
/// < in the text.
fn tag(text: &str) -> Option<(&str, usize)> {
    let begins = text[1..].starts_with(|c: char| c.is_ascii_alphabetic() || c == '/');
    let end = text.find('>').filter(|_| begins)?;
    Some((&text[1..end], end + 1))
}

/// Returns the address in `href`, with or without quotes around it. Only web and mail addresses are accepted.
fn href(tag: &str) -> Option<String> {
    let at = tag.to_ascii_lowercase().find("href")?;
    let said = tag[at + 4..].trim_start().strip_prefix('=')?.trim_start();
    let to = match said.chars().next()? {
        quote @ ('"' | '\'') => said[1..].split(quote).next()?,
        _ => said.split_whitespace().next()?,
    };
    let to = plain(&pieces(to));
    ["https://", "http://", "mailto:"].iter().any(|kind| to.starts_with(kind)).then_some(to)
}

fn entity(text: &str) -> (char, usize) {
    let known = text.find(';').filter(|end| *end <= 10).and_then(|end| {
        let name = &text[1..end];
        let number = name.strip_prefix('#').and_then(|number| match number.strip_prefix(['x', 'X']) {
            Some(hex) => u32::from_str_radix(hex, 16).ok(),
            None => number.parse().ok(),
        });
        let shown = match name {
            "amp" => '&',
            "lt" => '<',
            "gt" => '>',
            "quot" => '"',
            "apos" => '\'',
            "nbsp" => ' ',
            _ => char::from_u32(number?)?,
        };
        Some((shown, end + 1))
    });
    known.unwrap_or(('&', 1))
}

/// Shortens a text that has more than `longest` characters or more lines than `lines`.
pub fn cut(text: &str, longest: usize, lines: usize) -> String {
    let kept = text.lines().take(lines).collect::<Vec<_>>().join("\n");
    let kept: String = kept.chars().take(longest).collect();
    if kept.len() < text.len() { format!("{}…", kept.trim_end()) } else { kept }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn its_markup() {
        let of = |text: &str| plain(&pieces(text));
        assert_eq!(
            of("<b>Anna</b> &amp; Bo: 1 < 2 &lt;3<br/>see <i>you</i> "),
            "Anna & Bo: 1 < 2 <3\nsee you"
        );
        assert_eq!(of("a & b &unknown; &#39;c&#x27; <3"), "a & b &unknown; 'c' <3");
        let text = "Read <a href=\"https://a.se/?b=1&amp;c=2\">the <b>page</b></a> or <a href='file:///etc'>this</a>";
        let link = Some("https://a.se/?b=1&c=2".to_owned());
        let piece = |text: &str, bold, link| Piece { text: text.into(), bold, link, ..Piece::default() };
        let all = [
            piece("Read ", false, None),
            piece("the ", false, link.clone()),
            piece("page", true, link),
            piece(" or this", false, None),
        ];
        assert_eq!(pieces(text), all);
        assert_eq!(plain(&first(&all, 7)), "Read th");
    }

    #[test]
    fn the_same_news_from_two_apps() {
        let note = |id, title: &str, body: &str| Note {
            id,
            title: title.into(),
            body: body.into(),
            time: now(),
            ..Note::default()
        };
        let here = note(1, "Anna", "Lunch?\nAt twelve");
        let same = |title: &str, body: &str| note(2, title, body).twin([&here]).is_some();
        assert!(same("Gmail: Anna", "lunch?") && same("Signal", "\u{2068}Anna\u{2069}: Lunch?"));
        assert!(same("Signal", "Anna: Earlier\nLunch?") && !same("Anna", "Dinner?") && !same("Bo", "Lunch?"));
        assert!(note(1, "Anna", "Lunch?").twin([&here]).is_none());
        let old = Note { time: now() - SAME - 1, ..here.clone() };
        assert!(note(2, "Anna", "Lunch?").twin([&old]).is_none());
    }

    #[test]
    fn cut_where_its_long() {
        assert_eq!(
            (cut("one two", 4, 2), cut("a\nb\nc", 9, 2), cut("a\nb", 9, 2)),
            ("one…".into(), "a\nb…".into(), "a\nb".into())
        );
    }
}
