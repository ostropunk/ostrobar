//! A notification, and how its text is read.

use crate::mode::HeldPart;
use ostrobar_pill::now;
use serde::{Deserialize, Serialize};

/// If two apps tell the same news within this time, it is shown as one notification. In milliseconds.
const SAME_NEWS_TIME_MS: i64 = 600_000;

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Notification {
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
    pub pieces: Vec<TextPiece>,
    pub urgency: Urgency,
    /// Another pill shows the notification, so it isn't in the list here.
    pub is_shown_by_other_pill: bool,
    #[serde(skip)]
    pub live: LiveDetails,
}

/// What is only of use as long as the app knows the notification. It isn't saved.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct LiveDetails {
    /// The buttons. Each has the name of its action and the text on it.
    pub actions: Vec<(String, String)>,
    /// The text in the empty answer field. It is `None` if the app can't take an answer.
    pub reply_placeholder: Option<String>,
    /// The notification stays when one of its buttons is used.
    pub is_resident: bool,
    /// The notification isn't kept when its popup has gone.
    pub is_transient: bool,
    /// The name on the bus of the program that sent the notification. `process_ids` are its process and the
    /// parents of that.
    pub sender_bus_name: String,
    pub process_ids: Vec<u32>,
    /// Other apps that had the same news.
    pub other_apps: Vec<String>,
    /// The number of another notification with the same news. This one isn't shown then.
    pub duplicate_of: Option<i64>,
    /// The notification has been removed, but an open card still shows it.
    pub is_removed: bool,
    /// The user wants nothing to be saved, but the app still shows this notification.
    pub is_unsaved: bool,
    /// What the bar's mode keeps back of this notification until the mode ends.
    pub held_part: HeldPart,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct TextPiece {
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
    pub fn name(self) -> &'static str {
        match self {
            Self::Low => "low",
            Self::Normal => "normal",
            Self::Critical => "critical",
        }
    }
}

impl Notification {
    pub fn is_critical(&self) -> bool {
        self.urgency == Urgency::Critical
    }

    /// Whether the app does something when the notification itself is clicked.
    pub fn has_default_action(&self) -> bool {
        self.live.actions.iter().any(|(name, _)| name == "default")
    }

    /// Returns what the app's windows are probably called.
    pub fn app_id(&self) -> String {
        if self.entry.is_empty() { &self.app } else { &self.entry }.to_lowercase()
    }

    /// Whether an answer has to be pasted into the app's window. Signal can't take an answer directly here,
    /// so the text is pasted into the conversation, which the default action opens.
    pub fn needs_paste(&self) -> bool {
        self.live.reply_placeholder.is_none()
            && self.has_default_action()
            && [self.app_id(), self.app.to_lowercase()]
                .iter()
                .any(|name| name == "signal" || name == "signal-desktop")
    }

    /// Finds a recent notification with the same news as this one.
    pub fn find_duplicate<'a>(&self, notifications: impl IntoIterator<Item = &'a Self>) -> Option<&'a Self> {
        let own_news = self.news_pairs();
        let is_duplicate = |other: &&Self| {
            other.id != self.id
                && other.live.duplicate_of.is_none()
                && now() - other.time < SAME_NEWS_TIME_MS
                && other.news_pairs().iter().any(|pair| own_news.contains(pair))
        };
        notifications.into_iter().find(is_duplicate)
    }

    /// Returns the title, which is who it is from, together with the first line of the text. Another
    /// notification with the same pair has the same news.
    ///
    /// There can be several pairs, because a phone writes its notifications in other ways. The name of the
    /// app can come first in the title, such as "Gmail: Anna". The app can also be the title, with the sender
    /// in the text, such as "Signal" and "Anna: Hi". A conversation's earlier messages can then come before
    /// the new one.
    fn news_pairs(&self) -> Vec<(String, String)> {
        let normalize = |text: &str| {
            let text_without_marks: String = text.chars().filter(|c| !is_direction_mark(*c)).collect();
            text_without_marks.to_lowercase().split_whitespace().collect::<Vec<_>>().join(" ")
        };
        let title = normalize(&self.title);
        let lines: Vec<String> = self.body.lines().map(normalize).filter(|line| !line.is_empty()).collect();
        let Some(first_line) = lines.first().filter(|_| !title.is_empty()) else { return Vec::new() };
        let mut pairs = vec![(title.clone(), first_line.clone())];
        let split_name = |text: &str, max_characters| {
            let (name, rest) = text.split_once(':')?;
            let is_short = (1..=max_characters).contains(&name.chars().count());
            is_short.then(|| (name.trim().to_owned(), rest.trim().to_owned()))
        };
        if let Some((_, sender)) = split_name(&title, 30).filter(|(_, sender)| !sender.is_empty()) {
            pairs.push((sender, first_line.clone()));
        }
        if let Some((sender, message)) = split_name(first_line, 40) {
            let messages: Vec<_> = std::iter::once(message).chain(lines[1..].iter().cloned()).collect();
            let messages: Vec<_> = messages.into_iter().filter(|line| !line.is_empty()).collect();
            pairs.extend(
                [messages.first(), messages.last()]
                    .into_iter()
                    .flatten()
                    .map(|message| (sender.clone(), message.clone())),
            );
        }
        pairs
    }
}

/// Whether the character only sets the direction of the text. Phones put such characters around names.
fn is_direction_mark(c: char) -> bool {
    matches!(c, '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
}

/// Splits a text with markup into pieces.
pub fn parse_markup(markup: &str) -> Vec<TextPiece> {
    let mut pieces = vec![TextPiece::default()];
    let mut rest = markup;
    while let Some(index) = rest.find(['<', '&']) {
        append_text(&mut pieces, &rest[..index]);
        rest = &rest[index..];
        let length = if rest.starts_with('&') {
            let (character, length) = read_entity(rest);
            append_text(&mut pieces, character.encode_utf8(&mut [0; 4]));
            length
        } else if let Some((tag, length)) = read_tag(rest) {
            let is_closing = tag.starts_with('/');
            let name = tag.split(|c: char| c.is_whitespace() || c == '/').find(|part| !part.is_empty());
            let mut next_piece =
                TextPiece { text: String::new(), ..pieces.last().cloned().unwrap_or_default() };
            match name.unwrap_or_default().to_lowercase().as_str() {
                "b" | "strong" => next_piece.bold = !is_closing,
                "i" | "em" => next_piece.italic = !is_closing,
                "u" => next_piece.underlined = !is_closing,
                "a" => next_piece.link = if is_closing { None } else { read_link(tag) },
                "br" => next_piece.text = "\n".into(),
                "p" if is_closing => next_piece.text = "\n".into(),
                _ => {}
            }
            pieces.push(next_piece);
            length
        } else {
            append_text(&mut pieces, "<");
            1
        };
        rest = &rest[length..];
    }
    append_text(&mut pieces, rest);
    tidy_pieces(pieces)
}

fn append_text(pieces: &mut [TextPiece], text: &str) {
    if let Some(last) = pieces.last_mut() {
        last.text.push_str(text);
    }
}

/// Removes empty pieces and white space around the whole text, and joins pieces that look the same.
fn tidy_pieces(pieces: Vec<TextPiece>) -> Vec<TextPiece> {
    let mut joined: Vec<TextPiece> = Vec::new();
    for piece in pieces.into_iter().filter(|piece| !piece.text.is_empty()) {
        match joined
            .last_mut()
            .filter(|last| TextPiece { text: piece.text.clone(), ..(*last).clone() } == piece)
        {
            Some(last) => last.text.push_str(&piece.text),
            None => joined.push(piece),
        }
    }
    if let Some(first) = joined.first_mut() {
        first.text = first.text.trim_start().into();
    }
    if let Some(last) = joined.last_mut() {
        last.text.truncate(last.text.trim_end().len());
    }
    joined.retain(|piece| !piece.text.is_empty());
    joined
}

pub fn plain_text(pieces: &[TextPiece]) -> String {
    pieces.iter().map(|piece| piece.text.as_str()).collect()
}

/// Returns the first pieces, with no more than `max_characters` characters in total.
pub fn first_pieces(pieces: &[TextPiece], max_characters: usize) -> Vec<TextPiece> {
    let mut characters_left = max_characters;
    let mut taken_pieces = Vec::new();
    for piece in pieces {
        let text: String = piece.text.chars().take(characters_left).collect();
        characters_left -= text.chars().count();
        taken_pieces.push(TextPiece { text, ..piece.clone() });
        if characters_left == 0 {
            break;
        }
    }
    taken_pieces
}

/// Returns what is between < and >, and the length of the tag including them. Returns `None` if it is only a
/// < in the text.
fn read_tag(text: &str) -> Option<(&str, usize)> {
    let is_tag_start = text[1..].starts_with(|c: char| c.is_ascii_alphabetic() || c == '/');
    let end = text.find('>').filter(|_| is_tag_start)?;
    Some((&text[1..end], end + 1))
}

/// Returns the address in `read_link`, with or without quotes around it. Only web and mail addresses are accepted.
fn read_link(tag: &str) -> Option<String> {
    let href_start = tag.to_ascii_lowercase().find("href")?;
    let value = tag[href_start + 4..].trim_start().strip_prefix('=')?.trim_start();
    let address = match value.chars().next()? {
        quote @ ('"' | '\'') => value[1..].split(quote).next()?,
        _ => value.split_whitespace().next()?,
    };
    let address = plain_text(&parse_markup(address));
    ["https://", "http://", "mailto:"].iter().any(|scheme| address.starts_with(scheme)).then_some(address)
}

fn read_entity(text: &str) -> (char, usize) {
    let known_entity = text.find(';').filter(|end| *end <= 10).and_then(|end| {
        let name = &text[1..end];
        let code = name.strip_prefix('#').and_then(|digits| match digits.strip_prefix(['x', 'X']) {
            Some(hex) => u32::from_str_radix(hex, 16).ok(),
            None => digits.parse().ok(),
        });
        let character = match name {
            "amp" => '&',
            "lt" => '<',
            "gt" => '>',
            "quot" => '"',
            "apos" => '\'',
            "nbsp" => ' ',
            _ => char::from_u32(code?)?,
        };
        Some((character, end + 1))
    });
    known_entity.unwrap_or(('&', 1))
}

/// Shortens a text that has more than `max_characters` characters or more lines than `lines`.
pub fn shorten(text: &str, max_characters: usize, max_lines: usize) -> String {
    let shortened = text.lines().take(max_lines).collect::<Vec<_>>().join("\n");
    let shortened: String = shortened.chars().take(max_characters).collect();
    if shortened.len() < text.len() { format!("{}…", shortened.trim_end()) } else { shortened }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn markup_is_read() {
        let plain_text_of = |text: &str| plain_text(&parse_markup(text));
        assert_eq!(
            plain_text_of("<b>Anna</b> &amp; Bo: 1 < 2 &lt;3<br/>see <i>you</i> "),
            "Anna & Bo: 1 < 2 <3\nsee you"
        );
        assert_eq!(plain_text_of("a & b &unknown; &#39;c&#x27; <3"), "a & b &unknown; 'c' <3");
        let text = "Read <a href=\"https://a.se/?b=1&amp;c=2\">the <b>page</b></a> or <a href='file:///etc'>this</a>";
        let link = Some("https://a.se/?b=1&c=2".to_owned());
        let new_piece =
            |text: &str, bold, link| TextPiece { text: text.into(), bold, link, ..TextPiece::default() };
        let expected_pieces = [
            new_piece("Read ", false, None),
            new_piece("the ", false, link.clone()),
            new_piece("page", true, link),
            new_piece(" or this", false, None),
        ];
        assert_eq!(parse_markup(text), expected_pieces);
        assert_eq!(plain_text(&first_pieces(&expected_pieces, 7)), "Read th");
    }

    #[test]
    fn the_same_news_from_two_apps() {
        let new_notification = |id, title: &str, body: &str| Notification {
            id,
            title: title.into(),
            body: body.into(),
            time: now(),
            ..Notification::default()
        };
        let first_notification = new_notification(1, "Anna", "Lunch?\nAt twelve");
        let is_same_news = |title: &str, body: &str| {
            new_notification(2, title, body).find_duplicate([&first_notification]).is_some()
        };
        assert!(
            is_same_news("Gmail: Anna", "lunch?") && is_same_news("Signal", "\u{2068}Anna\u{2069}: Lunch?")
        );
        assert!(
            is_same_news("Signal", "Anna: Earlier\nLunch?")
                && !is_same_news("Anna", "Dinner?")
                && !is_same_news("Bo", "Lunch?")
        );
        assert!(new_notification(1, "Anna", "Lunch?").find_duplicate([&first_notification]).is_none());
        let old_notification =
            Notification { time: now() - SAME_NEWS_TIME_MS - 1, ..first_notification.clone() };
        assert!(new_notification(2, "Anna", "Lunch?").find_duplicate([&old_notification]).is_none());
    }

    #[test]
    fn long_texts_are_shortened() {
        assert_eq!(
            (shorten("one two", 4, 2), shorten("a\nb\nc", 9, 2), shorten("a\nb", 9, 2)),
            ("one…".into(), "a\nb…".into(), "a\nb".into())
        );
    }
}
