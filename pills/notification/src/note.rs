//! A notification, and what its text says.

use crate::mode::Back;
use ostrobar_pill::now;
use serde::{Deserialize, Serialize};

/// The same news from two apps within this is one notification, in ms.
const SAME: i64 = 600_000;

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Note {
    /// The number its app knows it by; below 0 for one from before a restart, whose app doesn't know it any more.
    pub id: i64,
    /// When it came, in ms.
    pub time: i64,
    pub app: String,
    /// The app's desktop entry.
    pub entry: String,
    /// The app's icon: its name, or a path.
    pub icon: String,
    /// The notification's own picture (a face, a cover): a path, or an icon's name.
    pub picture: String,
    pub title: String,
    /// Without its markup.
    pub body: String,
    /// The same in pieces, with how each looks.
    pub pieces: Vec<Piece>,
    pub urgency: Urgency,
    /// Another pill shows it: it isn't in the list here.
    pub elsewhere: bool,
    #[serde(skip)]
    pub live: Live,
}

/// What there is only as long as the app knows it.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Live {
    /// Its buttons: the action's name, and what it says.
    pub actions: Vec<(String, String)>,
    /// It can be answered; what the empty field says.
    pub reply: Option<String>,
    /// It stays when one of its buttons is used.
    pub resident: bool,
    /// It isn't kept once its popup has gone.
    pub transient: bool,
    /// Who sent it: its name on the bus, its process and that one's parents.
    pub sender: String,
    pub processes: Vec<u32>,
    /// The apps that had the same news.
    pub also: Vec<String>,
    /// The same news as another one, which it isn't shown beside.
    pub twin_of: Option<i64>,
    /// It's still on an open card, but isn't there any more.
    pub gone: bool,
    /// The user wants nothing kept, but its app still shows it.
    pub unkept: bool,
    /// What the bar's mode keeps back of it until it ends.
    pub back: Back,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Piece {
    pub text: String,
    pub bold: bool,
    pub italic: bool,
    pub underlined: bool,
    /// Where a link goes.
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

    /// What its app does when the notification itself is clicked.
    pub fn default_action(&self) -> bool {
        self.live.actions.iter().any(|(name, _)| name == "default")
    }

    /// What its windows are called.
    pub fn app_id(&self) -> String {
        if self.entry.is_empty() { &self.app } else { &self.entry }.to_lowercase()
    }

    /// Signal has no answering of its own here: the text is pasted into its conversation, which the default action opens.
    pub fn pastes(&self) -> bool {
        self.live.reply.is_none()
            && self.default_action()
            && [self.app_id(), self.app.to_lowercase()].iter().any(|a| a == "signal" || a == "signal-desktop")
    }

    /// The one among these that says the same, from a while ago at most.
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

    /// What makes it the same news as another: the title (who it's from) and the text's first line. A phone's
    /// notification may have its app in front ("Gmail: Anna"), or as its title with who it's from in the text ("Signal",
    /// "Anna: Hi"), a conversation's earlier messages first.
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

/// Marks that only turn the text's direction: a phone puts them round names.
fn is_direction(c: char) -> bool {
    matches!(c, '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
}

/// A text with markup, in pieces.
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

/// Without empty ones and those that look like the one before, and no space round the whole.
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

/// The same, no longer than this many characters.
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

/// What's between < and >, and how long that is with them. None: it's only a <.
fn tag(text: &str) -> Option<(&str, usize)> {
    let begins = text[1..].starts_with(|c: char| c.is_ascii_alphabetic() || c == '/');
    let end = text.find('>').filter(|_| begins)?;
    Some((&text[1..end], end + 1))
}

/// `href` with or without quotes.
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

/// Cut where it's longer than this many characters, or lines.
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
