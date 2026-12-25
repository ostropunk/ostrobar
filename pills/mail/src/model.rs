//! The parts of a mail, and how they are read.

use crate::html;
use mail_parser::{AddressList, Message, MessageParser, MessagePart, PartKind};
use ostrobar_pill::TemporaryFolder;
use serde::{Deserialize, Serialize};
use std::{borrow::Cow, fs, path::PathBuf};

/// The most characters that are shown of a mail's text. The rest is cut off.
const MAX_BODY_CHARS: usize = 200_000;
/// The largest picture that is shown, in bytes.
const MAX_PICTURE_BYTES: usize = 25_000_000;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Person {
    pub name: String,
    pub address: String,
}

impl Person {
    /// Returns the person's name, or the address if there is no name.
    pub fn name_or_address(&self) -> &str {
        if self.name.is_empty() { &self.address } else { &self.name }
    }

    /// Returns the name and the address as they are written in a mail, such as "Ada Made-up
    /// <ada@example.org>".
    pub fn name_and_address(&self) -> String {
        let is_special = |c: char| "()<>[]:;@\\,.\"".contains(c);
        match self.name.as_str() {
            "" => self.address.clone(),
            name if name.contains(is_special) => {
                format!("\"{}\" <{}>", name.replace('\\', "\\\\").replace('"', "\\\""), self.address)
            }
            name => format!("{name} <{}>", self.address),
        }
    }
}

/// Writes several people on one line, such as "Ada <ada@…>, bo@…".
pub fn format_people(people: &[Person]) -> String {
    people.iter().map(Person::name_and_address).collect::<Vec<_>>().join(", ")
}

/// Reads the people on a line that the user has typed. Anything that isn't an address is skipped.
pub fn parse_people(typed_text: &str) -> Vec<Person> {
    let line: String = typed_text.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    let header = format!("To: {line}\r\n\r\n");
    let message = MessageParser::default().parse_headers(header.as_bytes());
    message.map(|message| to_people(message.to())).unwrap_or_default()
}

fn to_people(addresses: Option<AddressList>) -> Vec<Person> {
    // An encoded name can have line breaks in it.
    let to_text = |value: Option<&str>| one_line(value.unwrap_or_default());
    let mailboxes = addresses.into_iter().flat_map(|address_list| address_list.mailboxes());
    let people = mailboxes
        .map(|mailbox| Person { name: to_text(mailbox.name()), address: to_text(mailbox.address()) });
    people
        .filter(|person| person.address.contains('@') && !person.address.contains(char::is_whitespace))
        .collect()
}

/// A mail as it is shown in a list.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MailSummary {
    pub uid: u32,
    pub from: Person,
    pub to: Vec<Person>,
    pub subject: String,
    /// When the mail was sent, in milliseconds since 1970. It is 0 if the mail doesn't say.
    pub sent_at: i64,
    pub is_seen: bool,
    pub is_starred: bool,
    pub is_answered: bool,
    pub has_attachment: bool,
    /// The people who want the answer, if the mail names others than the sender.
    pub reply_to: Vec<Person>,
    pub message_id: String,
    /// The ids of the mails before this one in the conversation.
    pub references: Vec<String>,
}

/// The headers that are fetched for a list.
pub const LIST_HEADERS: &str = "FROM TO CC SUBJECT DATE CONTENT-TYPE REPLY-TO MESSAGE-ID REFERENCES";

impl MailSummary {
    /// Reads a mail for a list. Also returns the people in Cc, for the suggestions.
    pub fn read_with_cc(uid: u32, flags: &[String], headers: &[u8]) -> (Self, Vec<Person>) {
        let has_flag = |flag: &str| flags.iter().any(|mail_flag| mail_flag.eq_ignore_ascii_case(flag));
        let mut summary = Self {
            uid,
            is_seen: has_flag("\\Seen"),
            is_starred: has_flag("\\Flagged"),
            is_answered: has_flag("\\Answered"),
            ..Self::default()
        };
        let Some(message) = MessageParser::default().parse_headers(headers) else {
            return (summary, Vec::new());
        };
        summary.from = to_people(message.from()).into_iter().next().unwrap_or_default();
        summary.to = to_people(message.to());
        summary.subject = one_line(message.subject().unwrap_or_default());
        summary.sent_at = sent_at(&message);
        let has_mixed_parts = message.content_type().is_some_and(|content_type| {
            content_type.ctype() == "multipart" && content_type.subtype() == Some("mixed")
        });
        summary.has_attachment = has_mixed_parts;
        summary.reply_to = to_people(message.reply_to());
        summary.message_id = message.message_id().unwrap_or_default().to_owned();
        summary.references = references(&message);
        (summary, to_people(message.cc()))
    }
}

fn references(message: &Message) -> Vec<String> {
    message.references().into_iter().flat_map(|ids| ids.iter().map(ToString::to_string)).collect()
}

fn sent_at(message: &Message) -> i64 {
    message.date().map_or(0, |date| date.to_timestamp() * 1000)
}

pub(crate) fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Attachment {
    pub part_number: u32,
    pub name: String,
    pub size: u64,
}

/// A picture in a mail.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MailPicture {
    /// The picture's file.
    Loaded(PathBuf),
    /// A picture on the web: its address and its description. It isn't fetched until the user asks for it,
    /// because that tells the sender that the mail has been read.
    OnWeb(String, String),
    /// The description of a picture that can't be shown.
    Missing(String),
}

/// A mail that is open.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OpenedMail {
    pub folder: String,
    pub uid: u32,
    pub subject: String,
    pub from: Person,
    pub to: Vec<Person>,
    pub cc: Vec<Person>,
    pub sent_at: i64,
    /// The text, with marks where the links and pictures are. See [`html`].
    pub body: String,
    pub links: Vec<String>,
    pub pictures: Vec<MailPicture>,
    pub attachments: Vec<Attachment>,
    pub is_seen: bool,
    pub is_starred: bool,
}

impl OpenedMail {
    /// Reads a mail and saves its pictures in the folder. The names of their files start with
    /// `file_prefix`.
    pub fn read_and_save_pictures(
        raw_mail: &[u8],
        picture_folder: &TemporaryFolder,
        file_prefix: &str,
    ) -> Option<Self> {
        let message = MessageParser::default().parse(raw_mail)?;
        let mut mail = Self {
            subject: one_line(message.subject().unwrap_or_default()),
            from: to_people(message.from()).into_iter().next().unwrap_or_default(),
            to: to_people(message.to()),
            cc: to_people(message.cc()),
            sent_at: sent_at(&message),
            attachments: attachments(&message),
            ..Self::default()
        };
        let attached_pictures = message.root().parts().filter_map(|part| {
            let is_picture = part
                .content_type()
                .is_some_and(|content_type| content_type.ctype().eq_ignore_ascii_case("image"));
            if !is_picture || !(1..=MAX_PICTURE_BYTES).contains(&part.decoded_len()) {
                return None;
            }
            let saved_file = picture_folder
                .save(&format!("{file_prefix}-{}", part.id()), |path| fs::write(path, part.decoded()));
            let path = saved_file.map_err(|e| eprintln!("a picture: {e}")).ok()?;
            Some((part.content_id().unwrap_or_default().trim_matches(['<', '>']).to_owned(), path))
        });
        let attached_pictures: Vec<_> = attached_pictures.collect();
        let (plain_text, html_text) = find_bodies(&message);
        // The HTML is used if there is no plain text, or if it has pictures that the plain text can't show.
        let html_text = html_text
            .filter(|html_text| plain_text.is_none() || html_text.to_ascii_lowercase().contains("<img"));
        let mut shown_paths = Vec::new();
        match html_text {
            Some(html_text) => {
                let parsed = html::parse_html(&html_text);
                (mail.body, mail.links) = (parsed.text, parsed.links);
                mail.pictures = parsed
                    .pictures
                    .into_iter()
                    .map(|picture| match picture.address.strip_prefix("cid:") {
                        Some(id) => match attached_pictures.iter().find(|(content_id, _)| content_id == id) {
                            Some((_, path)) => {
                                shown_paths.push(path.clone());
                                MailPicture::Loaded(path.clone())
                            }
                            None => MailPicture::Missing(picture.description),
                        },
                        None if picture.address.starts_with("http") => {
                            MailPicture::OnWeb(picture.address, picture.description)
                        }
                        None => MailPicture::Missing(picture.description),
                    })
                    .collect();
            }
            None => mail.body = html::remove_marks(&plain_text.unwrap_or_default()),
        }
        // Pictures that the text doesn't show itself are put after it.
        for (_, path) in attached_pictures.into_iter().filter(|(_, path)| !shown_paths.contains(path)) {
            mail.body += &format!("\n\n{}", html::picture_mark(mail.pictures.len()));
            mail.pictures.push(MailPicture::Loaded(path));
        }
        if let Some((end, _)) = mail.body.char_indices().nth(MAX_BODY_CHARS) {
            mail.body.truncate(end);
            mail.body.push_str("\n\n…");
        }
        Some(mail)
    }
}

/// Returns the mail's plain text and its HTML.
fn find_bodies(message: &Message) -> (Option<String>, Option<String>) {
    // If the mail only has one of the two, that part is in both lists, so its type is checked.
    let plain_text =
        message.text_body().find(|part| matches!(part.kind(), PartKind::Text)).and_then(|part| part.text());
    let is_html = |part: &MessagePart| matches!(part.kind(), PartKind::Html);
    // HTML with a name counts as an attachment to the parser, even when it is the same text as the plain one.
    let is_html_alternative = |part: &MessagePart| {
        let is_attachment = part.content_disposition().is_some_and(|disposition| disposition.is_attachment());
        let parent_subtype = part.parent().and_then(|parent| parent.content_type()?.subtype());
        is_html(part) && !is_attachment && parent_subtype == Some("alternative")
    };
    let html_part =
        message.html_body().find(is_html).or_else(|| message.root().parts().find(is_html_alternative));
    let html_text = html_part.and_then(|part| part.text());
    (plain_text.map(|text| text.replace("\r\n", "\n")), html_text.map(Cow::into_owned))
}

fn attachments(message: &Message) -> Vec<Attachment> {
    let attachments = message.root().parts().filter_map(|part| {
        let is_attachment = part.content_disposition().is_some_and(|disposition| disposition.is_attachment());
        let file_name = part.attachment_name();
        let is_multipart = matches!(part.kind(), PartKind::Multipart);
        if is_multipart || !is_attachment && file_name.is_none() {
            return None;
        }
        let size = match part.kind() {
            PartKind::Message(message) => message.raw().len() as u64,
            _ => part.decoded_len() as u64,
        };
        let name = file_name.map_or_else(|| format!("attachment-{}", part.id()), one_line);
        Some(Attachment { part_number: part.id(), name, size })
    });
    attachments.collect()
}

fn part_contents<'a>(part: &MessagePart<'a>) -> Cow<'a, [u8]> {
    match part.kind() {
        PartKind::Message(message) => message.raw().into(),
        _ => part.decoded(),
    }
}

/// Returns one of the mail's parts, to be saved as a file.
pub fn attachment_contents(raw_mail: &[u8], part_number: u32) -> Option<Vec<u8>> {
    MessageParser::default().parse(raw_mail)?.part(part_number).map(|part| part_contents(&part).into_owned())
}

/// What is needed from a mail to answer or forward it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OriginalMail {
    pub subject: String,
    pub from: Vec<Person>,
    /// The people who want the answer, if the mail names others than the sender.
    pub reply_to: Vec<Person>,
    pub to: Vec<Person>,
    pub cc: Vec<Person>,
    pub sent_at: i64,
    pub text: String,
    pub message_id: String,
    pub references: Vec<String>,
    /// The id of the mail that this one answers.
    pub in_reply_to: String,
    pub attachments: Vec<Attachment>,
}

impl OriginalMail {
    pub fn read(raw_mail: &[u8]) -> Option<Self> {
        let message = MessageParser::default().parse(raw_mail)?;
        let (plain_text, html_text) = find_bodies(&message);
        let text = plain_text
            .or_else(|| html_text.map(|html_text| html::html_to_plain_text(&html_text)))
            .unwrap_or_default();
        Some(Self {
            subject: one_line(message.subject().unwrap_or_default()),
            from: to_people(message.from()),
            reply_to: to_people(message.reply_to()),
            to: to_people(message.to()),
            cc: to_people(message.cc()),
            sent_at: sent_at(&message),
            text: text.trim_end().to_owned(),
            message_id: message.message_id().unwrap_or_default().to_owned(),
            references: references(&message),
            in_reply_to: message
                .in_reply_to()
                .and_then(|ids| ids.iter().next().map(ToString::to_string))
                .unwrap_or_default(),
            attachments: attachments(&message),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ada() -> Person {
        Person { name: "Ada Made-up".into(), address: "ada@example.org".into() }
    }

    #[test]
    fn people_as_they_are_typed() {
        assert_eq!(parse_people("Ada Made-up <ada@example.org>, "), [ada()]);
        let two_people = parse_people("\"Up, Bo\" <bo@example.org>, ada@example.org");
        assert_eq!(
            two_people.iter().map(Person::name_or_address).collect::<Vec<_>>(),
            ["Up, Bo", "ada@example.org"]
        );
        assert_eq!(parse_people(&format_people(&two_people)), two_people);
        assert!(parse_people("nobody").is_empty() && parse_people("").is_empty());
        assert_eq!(parse_people("Åsa Öberg <asa@example.org>")[0].name, "Åsa Öberg");
    }

    #[test]
    fn the_headers_for_a_list() {
        let headers = b"From: =?utf-8?q?=C3=85sa?= <asa@example.org>\r\nTo: ada@example.org\r\nCc: bo@example.org\r\n\
            Subject: Lunch\r\n at noon\r\nDate: Sat, 19 Dec 2026 10:00:00 +0100\r\nContent-Type: multipart/mixed; boundary=a\r\n\r\n";
        let (mail, cc_people) = MailSummary::read_with_cc(7, &["\\Seen".into(), "\\Flagged".into()], headers);
        assert_eq!((mail.from.name.as_str(), mail.subject.as_str()), ("Åsa", "Lunch at noon"));
        assert_eq!(
            (mail.sent_at, mail.is_seen, mail.is_starred, mail.is_answered, mail.has_attachment),
            (1_797_670_800_000, true, true, false, true)
        );
        assert_eq!(cc_people[0].address, "bo@example.org");
    }

    const SAMPLE_MAIL: &str = "From: Ada Made-up <ada@example.org>\r\nTo: bo@example.org\r\nSubject: Files\r\nMessage-ID: <2@example.org>\r\n\
        References: <0@example.org> <1@example.org>\r\nMIME-Version: 1.0\r\nContent-Type: multipart/mixed; boundary=a\r\n\r\n\
        --a\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Transfer-Encoding: quoted-printable\r\n\r\nH=C3=A4r =\r\nis it\r\n\
        --a\r\nContent-Type: application/pdf; name=\"a b.pdf\"\r\nContent-Disposition: attachment; filename=\"a b.pdf\"\r\n\
        Content-Transfer-Encoding: base64\r\n\r\naGVsbG8=\r\n--a--\r\n";

    #[test]
    fn a_text_and_its_file() {
        let opened_mail = OpenedMail::read_and_save_pictures(
            SAMPLE_MAIL.as_bytes(),
            &TemporaryFolder::new("mail-test"),
            "1",
        )
        .expect("a mail");
        assert_eq!((opened_mail.body.trim(), &opened_mail.from), ("Här is it", &ada()));
        let [attachment] = opened_mail.attachments.as_slice() else {
            panic!("{:?}", opened_mail.attachments)
        };
        assert_eq!((attachment.name.as_str(), attachment.size), ("a b.pdf", 5));
        assert_eq!(
            attachment_contents(SAMPLE_MAIL.as_bytes(), attachment.part_number).as_deref(),
            Some(&b"hello"[..])
        );
    }

    #[test]
    fn an_html_part_with_a_file_name() {
        let raw_mail = "From: bo@example.org\r\nContent-Type: multipart/alternative; boundary=a\r\n\r\n\
            --a\r\nContent-Type: text/plain\r\n\r\nHello\r\n\
            --a\r\nContent-Type: text/html; name=\"mail.html\"\r\n\r\n\
            <p>Hello</p><img src=\"https://example.org/a.png\" alt=\"A cat\">\r\n--a--\r\n";
        let opened_mail = OpenedMail::read_and_save_pictures(
            raw_mail.as_bytes(),
            &TemporaryFolder::new("mail-test-3"),
            "1",
        )
        .expect("a mail");
        assert_eq!(
            opened_mail.pictures,
            [MailPicture::OnWeb("https://example.org/a.png".into(), "A cat".into())]
        );
    }

    #[test]
    fn a_mail_in_a_mail() {
        let inner_mail = SAMPLE_MAIL.replace("boundary=a", "boundary=b").replace("--a", "--b");
        let raw_mail = format!(
            "From: bo@example.org\r\nContent-Type: multipart/mixed; boundary=c\r\n\r\n\
            --c\r\n\r\nSee below\r\n\
            --c\r\nContent-Type: message/rfc822\r\nContent-Disposition: attachment; filename=\"files.eml\"\r\n\r\n{inner_mail}\r\n\
            --c\r\nContent-Type: text/csv\r\nContent-Disposition: attachment; filename=\"c.csv\"\r\n\r\n1,2\r\n--c--\r\n"
        );
        let opened_mail = OpenedMail::read_and_save_pictures(
            raw_mail.as_bytes(),
            &TemporaryFolder::new("mail-test-2"),
            "1",
        )
        .expect("a mail");
        assert_eq!(opened_mail.body.trim(), "See below");
        let [mail_attachment, table_attachment] = opened_mail.attachments.as_slice() else {
            panic!("{:?}", opened_mail.attachments)
        };
        assert_eq!((mail_attachment.name.as_str(), table_attachment.name.as_str()), ("files.eml", "c.csv"));
        let inner_contents =
            attachment_contents(raw_mail.as_bytes(), mail_attachment.part_number).expect("the mail in it");
        assert_eq!(String::from_utf8_lossy(&inner_contents).trim(), inner_mail.trim());
        assert_eq!(
            attachment_contents(raw_mail.as_bytes(), table_attachment.part_number).as_deref(),
            Some(&b"1,2"[..])
        );
    }

    #[test]
    fn what_an_answer_needs() {
        let original = OriginalMail::read(SAMPLE_MAIL.as_bytes()).expect("a mail");
        assert_eq!((original.message_id.as_str(), original.references.len()), ("2@example.org", 2));
        assert_eq!(original.text, "Här is it");
    }

    #[test]
    fn fuzz_a_mail() {
        let fragments = [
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
        let picture_folder = TemporaryFolder::new("mail-fuzz");
        ostrobar_fuzz::fuzz("mail", &[SAMPLE_MAIL], &fragments, |input| {
            _ = MailSummary::read_with_cc(1, &[], input);
            _ = parse_people(&String::from_utf8_lossy(input));
            _ = OriginalMail::read(input);
            if let Some(opened_mail) = OpenedMail::read_and_save_pictures(input, &picture_folder, "1") {
                opened_mail
                    .attachments
                    .iter()
                    .for_each(|attachment| _ = attachment_contents(input, attachment.part_number));
            }
            picture_folder.clear();
        });
    }
}
