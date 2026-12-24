//! The parts of a mail, and how they are read.

use crate::html;
use mail_parser::{AddressList, Message, MessageParser, MessagePart, PartKind};
use ostrobar_pill::RuntimeFolder;
use serde::{Deserialize, Serialize};
use std::{borrow::Cow, fs, path::PathBuf};

/// The most characters that are shown of a mail's text. The rest is cut off.
const LONGEST: usize = 200_000;
/// The largest picture that is shown, in bytes.
const BIGGEST: usize = 25_000_000;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Person {
    pub name: String,
    pub addr: String,
}

impl Person {
    /// Returns the person's name, or the address if there is no name.
    pub fn who(&self) -> &str {
        if self.name.is_empty() { &self.addr } else { &self.name }
    }

    /// Returns the name and the address as they are written in a mail, such as "Ada Made-up
    /// <ada@example.org>".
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

/// Writes several people on one line, such as "Ada <ada@…>, bo@…".
pub fn written(people: &[Person]) -> String {
    people.iter().map(Person::whole).collect::<Vec<_>>().join(", ")
}

/// Reads the people on a line that the user has typed. Anything that isn't an address is skipped.
pub fn people(typed: &str) -> Vec<Person> {
    let line: String = typed.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    let header = format!("To: {line}\r\n\r\n");
    let read = MessageParser::default().parse_headers(header.as_bytes());
    read.map(|read| list(read.to())).unwrap_or_default()
}

fn list(addresses: Option<AddressList>) -> Vec<Person> {
    let text = |t: Option<&str>| t.unwrap_or_default().trim().to_owned();
    let all = addresses.into_iter().flat_map(|all| all.mailboxes());
    let all = all.map(|one| Person { name: text(one.name()), addr: text(one.address()) });
    all.filter(|one| one.addr.contains('@') && !one.addr.contains(char::is_whitespace)).collect()
}

/// A mail as it is shown in a list.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Envelope {
    pub uid: u32,
    pub from: Person,
    pub to: Vec<Person>,
    pub subject: String,
    /// When the mail was sent, in milliseconds since 1970. It is 0 if the mail doesn't say.
    pub date: i64,
    pub seen: bool,
    pub starred: bool,
    pub answered: bool,
    pub attachment: bool,
}

/// The headers that are fetched for a list.
pub const HEADERS: &str = "FROM TO CC SUBJECT DATE CONTENT-TYPE";

impl Envelope {
    /// Reads a mail for a list. Also returns the people in Cc, for the suggestions.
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

pub(crate) fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Attachment {
    pub part: u32,
    pub name: String,
    pub size: u64,
}

/// A picture in a mail.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Picture {
    /// The picture's file.
    Here(PathBuf),
    /// A picture on the web: its address and its description. It isn't fetched until the user asks for it,
    /// because that tells the sender that the mail has been read.
    Away(String, String),
    /// The description of a picture that can't be shown.
    Gone(String),
}

/// A mail that is open.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Letter {
    pub folder: String,
    pub uid: u32,
    pub subject: String,
    pub from: Person,
    pub to: Vec<Person>,
    pub cc: Vec<Person>,
    pub date: i64,
    /// The text, with marks where the links and pictures are. See [`html`].
    pub body: String,
    pub links: Vec<String>,
    pub pictures: Vec<Picture>,
    pub attachments: Vec<Attachment>,
    pub seen: bool,
    pub starred: bool,
}

impl Letter {
    /// Reads a mail and saves its pictures on the shelf. The names of their files start with `name`.
    pub fn read(raw: &[u8], shelf: &RuntimeFolder, name: &str) -> Option<Self> {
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
        let own = message.root().parts().filter_map(|part| {
            let is = part.content_type().is_some_and(|its| its.ctype().eq_ignore_ascii_case("image"));
            if !is || !(1..=BIGGEST).contains(&part.decoded_len()) {
                return None;
            }
            let put = shelf.save(&format!("{name}-{}", part.id()), |path| fs::write(path, part.decoded()));
            let path = put.map_err(|e| eprintln!("a picture: {e}")).ok()?;
            Some((part.content_id().unwrap_or_default().trim_matches(['<', '>']).to_owned(), path))
        });
        let own: Vec<_> = own.collect();
        let (plain, rich) = bodies(&message);
        // The HTML is used if there is no plain text, or if it has pictures that the plain text can't show.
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
        // Pictures that the text doesn't show itself are put after it.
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

/// Returns the mail's plain text and its HTML.
fn bodies(message: &Message) -> (Option<String>, Option<String>) {
    // If the mail only has one of the two, that part is in both lists, so its type is checked.
    let plain =
        message.text_body().find(|part| matches!(part.kind(), PartKind::Text)).and_then(|part| part.text());
    let is_html = |part: &MessagePart| matches!(part.kind(), PartKind::Html);
    // HTML with a name counts as an attachment to the parser, even when it is the same text as the plain one.
    let is_other_form = |part: &MessagePart| {
        let attached = part.content_disposition().is_some_and(|how| how.is_attachment());
        let within = part.parent().and_then(|parent| parent.content_type()?.subtype());
        is_html(part) && !attached && within == Some("alternative")
    };
    let rich = message.html_body().find(is_html).or_else(|| message.root().parts().find(is_other_form));
    let rich = rich.and_then(|part| part.text());
    (plain.map(|text| text.replace("\r\n", "\n")), rich.map(Cow::into_owned))
}

fn attachments(message: &Message) -> Vec<Attachment> {
    let all = message.root().parts().filter_map(|its| {
        let attached = its.content_disposition().is_some_and(|how| how.is_attachment());
        let named = its.attachment_name();
        let multipart = matches!(its.kind(), PartKind::Multipart);
        if multipart || !attached && named.is_none() {
            return None;
        }
        let size = match its.kind() {
            PartKind::Message(message) => message.raw().len() as u64,
            _ => its.decoded_len() as u64,
        };
        let name = named.map_or_else(|| format!("attachment-{}", its.id()), one_line);
        Some(Attachment { part: its.id(), name, size })
    });
    all.collect()
}

fn contents<'a>(part: &MessagePart<'a>) -> Cow<'a, [u8]> {
    match part.kind() {
        PartKind::Message(message) => message.raw().into(),
        _ => part.decoded(),
    }
}

/// Returns one of the mail's parts, to be saved as a file.
pub fn attached(raw: &[u8], part: u32) -> Option<Vec<u8>> {
    MessageParser::default().parse(raw)?.part(part).map(|part| contents(&part).into_owned())
}

/// What is needed from a mail to answer or forward it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Original {
    pub subject: String,
    pub from: Vec<Person>,
    /// The people who want the answer, if the mail names others than the sender.
    pub reply_to: Vec<Person>,
    pub to: Vec<Person>,
    pub cc: Vec<Person>,
    pub date: i64,
    pub text: String,
    pub id: String,
    pub references: Vec<String>,
    /// The id of the mail that this one answers.
    pub answers: String,
    pub attachments: Vec<Attachment>,
}

impl Original {
    pub fn read(raw: &[u8]) -> Option<Self> {
        let message = MessageParser::default().parse(raw)?;
        let (plain, rich) = bodies(&message);
        let text = plain.or_else(|| rich.map(|rich| html::plain(&rich))).unwrap_or_default();
        let references = message.references().into_iter().flat_map(|all| all.iter().map(ToString::to_string));
        Some(Self {
            subject: one_line(message.subject().unwrap_or_default()),
            from: list(message.from()),
            reply_to: list(message.reply_to()),
            to: list(message.to()),
            cc: list(message.cc()),
            date: date(&message),
            text: text.trim_end().to_owned(),
            id: message.message_id().unwrap_or_default().to_owned(),
            references: references.collect(),
            answers: message
                .in_reply_to()
                .and_then(|all| all.iter().next().map(ToString::to_string))
                .unwrap_or_default(),
            attachments: attachments(&message),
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
        let letter = Letter::read(MIXED.as_bytes(), &RuntimeFolder::new("mail-test"), "1").expect("a mail");
        assert_eq!((letter.body.trim(), &letter.from), ("Här is it", &ada()));
        let [file] = letter.attachments.as_slice() else { panic!("{:?}", letter.attachments) };
        assert_eq!((file.name.as_str(), file.size), ("a b.pdf", 5));
        assert_eq!(attached(MIXED.as_bytes(), file.part).as_deref(), Some(&b"hello"[..]));
    }

    #[test]
    fn html_with_a_name() {
        let mail = "From: bo@example.org\r\nContent-Type: multipart/alternative; boundary=a\r\n\r\n\
            --a\r\nContent-Type: text/plain\r\n\r\nHello\r\n\
            --a\r\nContent-Type: text/html; name=\"mail.html\"\r\n\r\n\
            <p>Hello</p><img src=\"https://example.org/a.png\" alt=\"A cat\">\r\n--a--\r\n";
        let letter = Letter::read(mail.as_bytes(), &RuntimeFolder::new("mail-test-3"), "1").expect("a mail");
        assert_eq!(letter.pictures, [Picture::Away("https://example.org/a.png".into(), "A cat".into())]);
    }

    #[test]
    fn a_mail_in_a_mail() {
        let inner = MIXED.replace("boundary=a", "boundary=b").replace("--a", "--b");
        let mail = format!(
            "From: bo@example.org\r\nContent-Type: multipart/mixed; boundary=c\r\n\r\n\
            --c\r\n\r\nSee below\r\n\
            --c\r\nContent-Type: message/rfc822\r\nContent-Disposition: attachment; filename=\"files.eml\"\r\n\r\n{inner}\r\n\
            --c\r\nContent-Type: text/csv\r\nContent-Disposition: attachment; filename=\"c.csv\"\r\n\r\n1,2\r\n--c--\r\n"
        );
        let letter = Letter::read(mail.as_bytes(), &RuntimeFolder::new("mail-test-2"), "1").expect("a mail");
        assert_eq!(letter.body.trim(), "See below");
        let [whole, table] = letter.attachments.as_slice() else { panic!("{:?}", letter.attachments) };
        assert_eq!((whole.name.as_str(), table.name.as_str()), ("files.eml", "c.csv"));
        let whole = attached(mail.as_bytes(), whole.part).expect("the mail in it");
        assert_eq!(String::from_utf8_lossy(&whole).trim(), inner.trim());
        assert_eq!(attached(mail.as_bytes(), table.part).as_deref(), Some(&b"1,2"[..]));
    }

    #[test]
    fn what_an_answer_needs() {
        let original = Original::read(MIXED.as_bytes()).expect("a mail");
        assert_eq!((original.id.as_str(), original.references.len()), ("2@example.org", 2));
        assert_eq!(original.text, "Här is it");
    }

    #[test]
    fn fuzz_a_mail() {
        let words = [
            "From: ",
            "To: ",
            "Subject: ",
            "Date: ",
            "Content-Type: ",
            "multipart/mixed; boundary=a",
            "message/rfc822",
            "text/html",
            "image/png",
            "Content-Type: message/rfc822\r\n\r\n",
            "Content-Type: multipart/mixed; boundary=a\r\n\r\n--a\r\n",
            "Content-Transfer-Encoding: base64",
            "Content-Disposition: attachment; filename*0*=utf-8''",
            "Content-ID: <1>",
            "<img src=cid:1>",
            "--a\r\n",
            "--a--",
            "\r\n",
            "\r\n\r\n",
            "\n",
            "=?utf-8?q?",
            "?=",
            "=C3",
            "<",
            ">",
            "\"",
            "(",
            ")",
            ",",
            ";",
            ":",
            "@",
            "é",
            "Sat, 99 Dec 99999 99:99:99 +9999",
        ];
        let shelf = RuntimeFolder::new("mail-fuzz");
        ostrobar_fuzz::fuzz("mail", &[MIXED], &words, |input| {
            _ = Envelope::read(1, &[], input);
            _ = people(&String::from_utf8_lossy(input));
            _ = Original::read(input);
            if let Some(letter) = Letter::read(input, &shelf, "1") {
                letter.attachments.iter().for_each(|one| _ = attached(input, one.part));
            }
            shelf.clear();
        });
    }
}
