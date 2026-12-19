//! What a mail is made of, and how it's read.

use crate::html;
use mail_parser::{Address, HeaderValue, Message, MessageParser, MimeHeaders, PartType};
use ostrobar_pill::Shelf;
use serde::{Deserialize, Serialize};
use std::{fs, path::PathBuf};

/// A longer text isn't shown whole, in characters.
const LONGEST: usize = 200_000;
/// A bigger picture isn't shown, in bytes.
const BIGGEST: usize = 25_000_000;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Person {
    pub name: String,
    pub addr: String,
}

impl Person {
    /// Their name, or their address.
    pub fn who(&self) -> &str {
        if self.name.is_empty() { &self.addr } else { &self.name }
    }

    /// As it's written to: "Ada Made-up <ada@example.org>".
    pub fn whole(&self) -> String {
        let special = |c: char| "()<>[]:;@\\,.\"".contains(c);
        match self.name.as_str() {
            "" => self.addr.clone(),
            name if name.contains(special) => {
                format!("\"{}\" <{}>", name.replace('\\', "\\\\").replace('"', "\\\""), self.addr)
            }
            name => format!("{name} <{}>", self.addr),
        }
    }
}

/// "Ada <ada@…>, bo@…"
pub fn written(people: &[Person]) -> String {
    people.iter().map(Person::whole).collect::<Vec<_>>().join(", ")
}

/// Those in a line of them, as they're typed. What isn't an address isn't there.
pub fn people(typed: &str) -> Vec<Person> {
    let line: String = typed.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    let header = format!("To: {line}\r\n\r\n");
    let read = MessageParser::default().parse_headers(header.as_bytes());
    read.map(|read| list(read.to())).unwrap_or_default()
}

fn list(address: Option<&Address>) -> Vec<Person> {
    let text = |t: Option<&str>| t.unwrap_or_default().trim().to_owned();
    let all = address.into_iter().flat_map(Address::iter);
    let all = all.map(|one| Person { name: text(one.name()), addr: text(one.address()) });
    all.filter(|one| one.addr.contains('@') && !one.addr.contains(char::is_whitespace)).collect()
}

/// A mail as it is in a list.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Envelope {
    pub uid: u32,
    pub from: Person,
    pub to: Vec<Person>,
    pub subject: String,
    /// When, in ms.
    pub date: i64,
    pub seen: bool,
    pub starred: bool,
    pub answered: bool,
    pub attachment: bool,
}

/// Those of its headers that are asked for.
pub const HEADERS: &str = "FROM TO CC SUBJECT DATE CONTENT-TYPE";

impl Envelope {
    /// And the others it names, for the address book.
    pub fn read(uid: u32, flags: &[String], headers: &[u8]) -> (Self, Vec<Person>) {
        let has = |flag: &str| flags.iter().any(|one| one.eq_ignore_ascii_case(flag));
        let mut new = Self {
            uid,
            seen: has("\\Seen"),
            starred: has("\\Flagged"),
            answered: has("\\Answered"),
            ..Self::default()
        };
        let Some(read) = MessageParser::default().parse_headers(headers) else { return (new, Vec::new()) };
        new.from = list(read.from()).into_iter().next().unwrap_or_default();
        new.to = list(read.to());
        new.subject = one_line(read.subject().unwrap_or_default());
        new.date = date(&read);
        let mixed = read
            .content_type()
            .is_some_and(|its| its.ctype() == "multipart" && its.subtype() == Some("mixed"));
        new.attachment = mixed;
        (new, list(read.cc()))
    }
}

fn date(message: &Message) -> i64 {
    message.date().map_or(0, |date| date.to_timestamp() * 1000)
}

fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Attachment {
    pub part: usize,
    pub name: String,
    pub size: u64,
}

/// A picture in it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Picture {
    /// Its file.
    Here(PathBuf),
    /// On the web: its address, and what it's said to be. It isn't fetched before the user says so: it tells the sender that it's read.
    Away(String, String),
    /// It can't be shown; what it's said to be.
    Gone(String),
}

/// A mail that's open.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Letter {
    pub folder: String,
    pub uid: u32,
    pub subject: String,
    pub from: Person,
    pub to: Vec<Person>,
    pub cc: Vec<Person>,
    pub date: i64,
    /// With marks in it where links and pictures are ([`html`]).
    pub body: String,
    pub links: Vec<String>,
    pub pictures: Vec<Picture>,
    pub attachments: Vec<Attachment>,
    pub seen: bool,
    pub starred: bool,
}

impl Letter {
    /// `name`: of its pictures' files.
    pub fn read(raw: &[u8], shelf: &Shelf, name: &str) -> Option<Self> {
        let message = MessageParser::default().parse(raw)?;
        let mut new = Self {
            subject: one_line(message.subject().unwrap_or_default()),
            from: list(message.from()).into_iter().next().unwrap_or_default(),
            to: list(message.to()),
            cc: list(message.cc()),
            date: date(&message),
            attachments: attachments(&message),
            ..Self::default()
        };
        let own = message.parts.iter().enumerate().filter_map(|(i, part)| {
            let is = part.content_type().is_some_and(|its| its.ctype().eq_ignore_ascii_case("image"));
            let bytes = part.contents();
            if !is || bytes.is_empty() || bytes.len() > BIGGEST {
                return None;
            }
            let put = shelf.put(&format!("{name}-{i}"), |path| fs::write(path, bytes));
            let path = put.map_err(|e| eprintln!("a picture: {e}")).ok()?;
            Some((part.content_id().unwrap_or_default().trim_matches(['<', '>']).to_owned(), path))
        });
        let own: Vec<_> = own.collect();
        let (plain, rich) = bodies(&message);
        // (the HTML when there's nothing else, or when it has pictures the text can't show)
        let rich = rich.filter(|rich| plain.is_none() || rich.to_ascii_lowercase().contains("<img"));
        let mut used = Vec::new();
        match rich {
            Some(rich) => {
                let read = html::read(&rich);
                (new.body, new.links) = (read.text, read.links);
                new.pictures = read
                    .pictures
                    .into_iter()
                    .map(|one| match one.address.strip_prefix("cid:") {
                        Some(id) => match own.iter().find(|(its, _)| its == id) {
                            Some((_, path)) => {
                                used.push(path.clone());
                                Picture::Here(path.clone())
                            }
                            None => Picture::Gone(one.says),
                        },
                        None if one.address.starts_with("http") => Picture::Away(one.address, one.says),
                        None => Picture::Gone(one.says),
                    })
                    .collect();
            }
            None => new.body = html::clean(&plain.unwrap_or_default()),
        }
        // (those the text doesn't show itself come after it)
        for (_, path) in own.into_iter().filter(|(_, path)| !used.contains(path)) {
            new.body += &format!("\n\n{}", html::picture(new.pictures.len()));
            new.pictures.push(Picture::Here(path));
        }
        if let Some((at, _)) = new.body.char_indices().nth(LONGEST) {
            new.body.truncate(at);
            new.body.push_str("\n\n…");
        }
        Some(new)
    }
}

/// Its text, and its HTML.
fn bodies(message: &Message) -> (Option<String>, Option<String>) {
    // (a part that's only there in one form is in both lists)
    let plain = message.text_bodies().find_map(|part| match &part.body {
        PartType::Text(text) => Some(text.replace("\r\n", "\n")),
        _ => None,
    });
    let rich = message.html_bodies().find_map(|part| match &part.body {
        PartType::Html(text) => Some(text.to_string()),
        _ => None,
    });
    (plain, rich)
}

fn attachments(message: &Message) -> Vec<Attachment> {
    let all = message.parts.iter().enumerate().filter_map(|(part, its)| {
        let attached = its.content_disposition().is_some_and(|how| how.is_attachment());
        let named = its.attachment_name();
        let multipart = matches!(its.body, PartType::Multipart(_));
        if multipart || !attached && named.is_none() {
            return None;
        }
        let name = named.map_or_else(|| format!("attachment-{part}"), one_line);
        Some(Attachment { part, name, size: contents(its).len() as u64 })
    });
    all.collect()
}

fn contents<'a>(part: &'a mail_parser::MessagePart) -> &'a [u8] {
    match &part.body {
        PartType::Message(message) => message.raw_message(),
        _ => part.contents(),
    }
}

/// One of its parts, to be saved.
pub fn attached(raw: &[u8], part: usize) -> Option<Vec<u8>> {
    MessageParser::default().parse(raw)?.parts.get(part).map(|part| contents(part).to_vec())
}

/// What an answer needs of it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Original {
    pub subject: String,
    pub from: Vec<Person>,
    /// Who wants the answer.
    pub reply_to: Vec<Person>,
    pub to: Vec<Person>,
    pub cc: Vec<Person>,
    pub date: i64,
    pub text: String,
    pub id: String,
    pub references: Vec<String>,
}

impl Original {
    pub fn read(raw: &[u8]) -> Option<Self> {
        let message = MessageParser::default().parse(raw)?;
        let (plain, rich) = bodies(&message);
        let text = plain.or_else(|| rich.map(|rich| html::plain(&rich))).unwrap_or_default();
        let references = match message.references() {
            HeaderValue::Text(one) => vec![one.to_string()],
            HeaderValue::TextList(all) => all.iter().map(ToString::to_string).collect(),
            _ => Vec::new(),
        };
        Some(Self {
            subject: one_line(message.subject().unwrap_or_default()),
            from: list(message.from()),
            reply_to: list(message.reply_to()),
            to: list(message.to()),
            cc: list(message.cc()),
            date: date(&message),
            text: text.trim_end().to_owned(),
            id: message.message_id().unwrap_or_default().to_owned(),
            references,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ada() -> Person {
        Person { name: "Ada Made-up".into(), addr: "ada@example.org".into() }
    }

    #[test]
    fn people_as_they_are_typed() {
        assert_eq!(people("Ada Made-up <ada@example.org>, "), [ada()]);
        let two = people("\"Up, Bo\" <bo@example.org>, ada@example.org");
        assert_eq!(two.iter().map(Person::who).collect::<Vec<_>>(), ["Up, Bo", "ada@example.org"]);
        assert_eq!(people(&written(&two)), two);
        assert!(people("nobody").is_empty() && people("").is_empty());
        assert_eq!(people("Åsa Öberg <asa@example.org>")[0].name, "Åsa Öberg");
    }

    #[test]
    fn an_envelope() {
        let headers = b"From: =?utf-8?q?=C3=85sa?= <asa@example.org>\r\nTo: ada@example.org\r\nCc: bo@example.org\r\n\
            Subject: Lunch\r\n at noon\r\nDate: Sat, 19 Dec 2026 10:00:00 +0100\r\nContent-Type: multipart/mixed; boundary=a\r\n\r\n";
        let (mail, others) = Envelope::read(7, &["\\Seen".into(), "\\Flagged".into()], headers);
        assert_eq!((mail.from.name.as_str(), mail.subject.as_str()), ("Åsa", "Lunch at noon"));
        assert_eq!(
            (mail.date, mail.seen, mail.starred, mail.answered, mail.attachment),
            (1_797_670_800_000, true, true, false, true)
        );
        assert_eq!(others[0].addr, "bo@example.org");
    }

    const MIXED: &str = "From: Ada Made-up <ada@example.org>\r\nTo: bo@example.org\r\nSubject: Files\r\nMessage-ID: <2@example.org>\r\n\
        References: <0@example.org> <1@example.org>\r\nMIME-Version: 1.0\r\nContent-Type: multipart/mixed; boundary=a\r\n\r\n\
        --a\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Transfer-Encoding: quoted-printable\r\n\r\nH=C3=A4r =\r\nis it\r\n\
        --a\r\nContent-Type: application/pdf; name=\"a b.pdf\"\r\nContent-Disposition: attachment; filename=\"a b.pdf\"\r\n\
        Content-Transfer-Encoding: base64\r\n\r\naGVsbG8=\r\n--a--\r\n";

    #[test]
    fn a_text_and_its_file() {
        let letter = Letter::read(MIXED.as_bytes(), &Shelf::new("mail-test"), "1").expect("a mail");
        assert_eq!((letter.body.trim(), &letter.from), ("Här is it", &ada()));
        let [file] = letter.attachments.as_slice() else { panic!("{:?}", letter.attachments) };
        assert_eq!((file.name.as_str(), file.size), ("a b.pdf", 5));
        assert_eq!(attached(MIXED.as_bytes(), file.part).as_deref(), Some(&b"hello"[..]));
    }

    #[test]
    fn what_an_answer_needs() {
        let original = Original::read(MIXED.as_bytes()).expect("a mail");
        assert_eq!((original.id.as_str(), original.references.len()), ("2@example.org", 2));
        assert_eq!(original.text, "Här is it");
    }
}
