//! Mail that the user writes: what an answer contains from the start, and how the mail is sent.

use crate::{
    account::Account,
    connection::{Connection, ConnectionProblem},
    model::{MailSummary, OriginalMail, Person, format_people, parse_people},
};
use gio::glib;
use mail_builder::{MessageBuilder, headers::address::Address};
use ostrobar_pill::{DateTimeFormat, Texts};
use std::{fs, path::PathBuf};

/// The largest total size of the attached files, in bytes. Most servers don't accept more.
const MAX_ATTACHMENTS_BYTES: u64 = 25 * 1024 * 1024;
/// What the Message-ID of a draft that the pill has saved starts with. The pill only removes such drafts, and
/// never one from another mail program, which may have more in it than the pill can show.
const DRAFT_ID_PREFIX: &str = "ostrobar-draft-";
/// How long the server may take to answer, in seconds.
const ANSWER_TIME_LIMIT_SECONDS: u32 = 60;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DraftKind {
    Reply,
    ReplyAll,
    Forward,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Draft {
    pub to: String,
    pub cc: String,
    pub subject: String,
    pub body: String,
    pub attached_files: Vec<PathBuf>,
    /// The id of the mail that this one answers. `references` has the ids of the mails before it too.
    pub in_reply_to: String,
    pub references: Vec<String>,
    /// The folder and the number of the mail that this one answers, so that it can be marked as answered.
    pub answered_mail: Option<(String, u32)>,
}

/// Why a mail couldn't be sent.
#[derive(Debug, Clone)]
pub enum DraftProblem {
    NoRecipient,
    TooBig,
    UnreadableFile(String, String),
    /// The mail itself couldn't be made. The text is the program's own.
    Unwritable(String),
    Connection(ConnectionProblem),
}

/// Creates a Message-ID for a draft that is saved.
pub fn new_draft_id(account: &Account) -> String {
    format!("{DRAFT_ID_PREFIX}{}", new_message_id(account))
}

pub fn is_saved_by_pill(id: &str) -> bool {
    id.starts_with(DRAFT_ID_PREFIX)
}

fn new_message_id(account: &Account) -> String {
    let own_address = account.address();
    let host = own_address.rsplit_once('@').map_or("localhost", |address_parts| address_parts.1);
    format!("{}@{host}", glib::uuid_string_random())
}

impl Draft {
    /// Returns a saved draft, to go on writing it. Its attachments have been saved as `attached_files`.
    pub fn from_saved(saved: OriginalMail, attached_files: Vec<PathBuf>) -> Self {
        Self {
            to: format_people(&saved.to),
            cc: format_people(&saved.cc),
            subject: saved.subject,
            body: saved.text,
            attached_files,
            in_reply_to: saved.in_reply_to,
            references: saved.references,
            answered_mail: None,
        }
    }

    /// Creates an answer to a mail, or a copy of it to forward.
    pub fn from_original(
        kind: DraftKind,
        original: &OriginalMail,
        own_address: &str,
        texts: &Texts,
        date_time_format: &DateTimeFormat,
    ) -> Self {
        let t = |key: &str| texts.t(key, &[]);
        let sent_time = format!(
            "{} {}",
            date_time_format.date_with_year_at(original.sent_at),
            date_time_format.time(original.sent_at)
        );
        if kind == DraftKind::Forward {
            let head = format!(
                "\n\n---------- {} ----------\n{}: {}\n{}: {sent_time}\n{}: {}\n{}: {}\n\n",
                t("forwarded_message"),
                t("from_label"),
                format_people(&original.from),
                t("date"),
                t("subject"),
                original.subject,
                t("to_label"),
                format_people(&original.to),
            );
            let subject = add_subject_prefix("Fwd: ", &["fwd:", "fw:", "vb:"], &original.subject);
            return Self { subject, body: head + &original.text, ..Self::default() };
        }
        let is_own = |person: &Person| person.address.eq_ignore_ascii_case(own_address);
        let to = people_to_answer(&original.from, &original.reply_to, own_address);
        let mut cc: Vec<Person> = Vec::new();
        if kind == DraftKind::ReplyAll {
            for person in original.to.iter().chain(&original.cc).filter(|person| !is_own(person)) {
                let has_same_address = |other: &Person| other.address.eq_ignore_ascii_case(&person.address);
                if !to.iter().chain(&cc).any(has_same_address) {
                    cc.push(person.clone());
                }
            }
        }
        let sender_name = original.from.first().map_or("?", Person::name_or_address);
        let intro_line =
            texts.t("on_wrote", &[("when", sent_time.as_str().into()), ("who", sender_name.into())]);
        let quote_line = |line: &str| if line.is_empty() { ">".to_owned() } else { format!("> {line}") };
        let quoted_lines: Vec<_> = original.text.lines().map(quote_line).collect();
        Self {
            to: format_people(&to),
            cc: format_people(&cc),
            subject: add_reply_prefix(&original.subject),
            body: format!("\n\n{intro_line}\n{}\n", quoted_lines.join("\n")),
            in_reply_to: original.message_id.clone(),
            references: references_of_answer(&original.references, &original.message_id),
            ..Self::default()
        }
    }

    /// Creates a reply to a mail that couldn't be read. Everything but the quoted text is known from the list. `folder` is
    /// the folder that the mail is in.
    pub fn reply_without_original(mail: &MailSummary, own_address: &str, folder: &str, body: String) -> Self {
        Self {
            to: format_people(&people_to_answer(
                std::slice::from_ref(&mail.from),
                &mail.reply_to,
                own_address,
            )),
            subject: add_reply_prefix(&mail.subject),
            body,
            in_reply_to: mail.message_id.clone(),
            references: references_of_answer(&mail.references, &mail.message_id),
            answered_mail: Some((folder.into(), mail.uid)),
            ..Self::default()
        }
    }

    /// Whether there is nothing in the draft that would be lost if it were thrown away.
    pub fn is_empty(&self) -> bool {
        self.attached_files.is_empty()
            && [&self.to, &self.cc, &self.subject, &self.body].iter().all(|text| text.trim().is_empty())
    }

    /// Whether the mail goes to one address only, and that is the person's own or another one at the same domain.
    pub fn goes_only_to_domain_of(&self, person: &Person) -> bool {
        let domain = |person: &Person| person.address.rsplit('@').next().unwrap_or_default().to_lowercase();
        matches!(self.recipients().as_slice(), [recipient] if domain(recipient) == domain(person))
    }

    pub fn recipients(&self) -> Vec<Person> {
        parse_people(&format!("{}, {}", self.to, self.cc))
    }

    /// Builds the mail as it is sent or saved. `id` is its Message-ID.
    pub fn build_mail(&self, account: &Account, id: String) -> Result<Vec<u8>, DraftProblem> {
        let address_list = |people: Vec<Person>| {
            let to_address = |person: Person| {
                Address::new_address(Some(person.name).filter(|name| !name.is_empty()), person.address)
            };
            Address::new_list(people.into_iter().map(to_address).collect())
        };
        let mut mail = MessageBuilder::new()
            .from(address_list(parse_people(&account.from)))
            .subject(self.subject.split_whitespace().collect::<Vec<_>>().join(" "))
            .message_id(id)
            .text_body(self.body.replace("\r\n", "\n"));
        let (to, cc) = (parse_people(&self.to), parse_people(&self.cc));
        if !to.is_empty() {
            mail = mail.to(address_list(to));
        }
        if !cc.is_empty() {
            mail = mail.cc(address_list(cc));
        }
        if !self.in_reply_to.is_empty() {
            mail = mail.in_reply_to(self.in_reply_to.clone()).references(self.references.clone());
        }
        let mut size = 0;
        for path in &self.attached_files {
            let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
            size += fs::metadata(path).map_or(0, |metadata| metadata.len());
            if size > MAX_ATTACHMENTS_BYTES {
                return Err(DraftProblem::TooBig);
            }
            let contents =
                fs::read(path).map_err(|e| DraftProblem::UnreadableFile(name.clone(), e.to_string()))?;
            let (content_type, _) = gio::content_type_guess(Some(path), None::<&[u8]>);
            mail = mail.attachment(content_type.to_string(), name, contents);
        }
        mail.write_to_vec().map_err(|e| DraftProblem::Unwritable(e.to_string()))
    }

    /// Sends the mail, and returns it so that it can be saved among the sent mail. It can take a while.
    pub fn send(&self, account: &Account, password: &str) -> Result<Vec<u8>, DraftProblem> {
        let recipients = self.recipients();
        if recipients.is_empty() {
            return Err(DraftProblem::NoRecipient);
        }
        let mail = self.build_mail(account, new_message_id(account))?;
        send_with_smtp(account, password, &recipients, &mail).map_err(DraftProblem::Connection)?;
        Ok(mail)
    }
}

/// Returns whom a reply goes to: those who want the answers, and otherwise the sender. The user's own address is left
/// out, unless it is the only one.
fn people_to_answer(from: &[Person], reply_to: &[Person], own_address: &str) -> Vec<Person> {
    let people = if reply_to.is_empty() { from } else { reply_to };
    let others = people.iter().filter(|person| !person.address.eq_ignore_ascii_case(own_address));
    let others: Vec<_> = others.cloned().collect();
    if others.is_empty() { people.to_vec() } else { others }
}

/// Returns the ids of the mails that an answer belongs with: those that the original belongs with, and the original.
fn references_of_answer(references: &[String], message_id: &str) -> Vec<String> {
    references
        .iter()
        .map(String::as_str)
        .chain([message_id])
        .filter(|id| !id.is_empty())
        .map(Into::into)
        .collect()
}

fn add_reply_prefix(subject: &str) -> String {
    add_subject_prefix("Re: ", &["re:", "sv:"], subject)
}

/// Puts "Re: " or "Fwd: " before the subject, unless it already starts with something like it.
fn add_subject_prefix(prefix: &str, known_prefixes: &[&str], subject: &str) -> String {
    let lowercase_subject = subject.to_lowercase();
    if known_prefixes.iter().any(|known_prefix| lowercase_subject.starts_with(known_prefix)) {
        subject.into()
    } else {
        format!("{prefix}{subject}")
    }
}

/// Sends the mail with SMTP (RFC 5321).
fn send_with_smtp(
    account: &Account,
    password: &str,
    recipients: &[Person],
    mail: &[u8],
) -> Result<(), ConnectionProblem> {
    // The server asks for the name of this computer. It doesn't need to know it, so it gets this address
    // instead.
    const HELLO: &str = "EHLO [127.0.0.1]";
    let server = &account.smtp;
    let mut connection = Connection::connect(server, ANSWER_TIME_LIMIT_SECONDS)?;
    read_answer(&mut connection, 220)?;
    let mut capabilities = send_command(&mut connection, HELLO, 250)?;
    if !server.starts_with_tls {
        send_command(&mut connection, "STARTTLS", 220)?;
        connection = connection.upgrade_to_tls(server)?;
        capabilities = send_command(&mut connection, HELLO, 250)?;
    }
    let sign_in_methods =
        capabilities.iter().find_map(|line| line.to_uppercase().strip_prefix("AUTH ").map(ToOwned::to_owned));
    let sign_in_methods = sign_in_methods.unwrap_or_default();
    if sign_in_methods.split(' ').any(|method| method == "LOGIN")
        && !sign_in_methods.split(' ').any(|method| method == "PLAIN")
    {
        send_command(&mut connection, "AUTH LOGIN", 334)?;
        send_command(&mut connection, &glib::base64_encode(server.user.as_bytes()), 334)?;
        send_command(&mut connection, &glib::base64_encode(password.as_bytes()), 235)?;
    } else {
        let credentials = format!("\0{}\0{password}", server.user);
        send_command(
            &mut connection,
            &format!("AUTH PLAIN {}", glib::base64_encode(credentials.as_bytes())),
            235,
        )?;
    }
    send_command(&mut connection, &format!("MAIL FROM:<{}>", account.address()), 250)?;
    for person in recipients {
        send_command(&mut connection, &format!("RCPT TO:<{}>", person.address), 250)?;
    }
    send_command(&mut connection, "DATA", 354)?;
    connection.write(&to_smtp_data(mail))?;
    read_answer(&mut connection, 250)?;
    // The mail has been sent, whatever the server answers here.
    let _ = send_command(&mut connection, "QUIT", 221);
    Ok(())
}

/// Prepares the mail for SMTP. Each line ends with CR and LF, and a dot at the start of a line is doubled. A
/// line with only a dot is the end of the mail.
fn to_smtp_data(mail: &[u8]) -> Vec<u8> {
    let mut smtp_data = Vec::with_capacity(mail.len() + mail.len() / 40);
    let mail = mail.strip_suffix(b"\n").unwrap_or(mail);
    for line in mail.split(|b| *b == b'\n') {
        let line = line.strip_suffix(b"\r").unwrap_or(line);
        if line.starts_with(b".") {
            smtp_data.push(b'.');
        }
        smtp_data.extend(line);
        smtp_data.extend(b"\r\n");
    }
    smtp_data.extend(b".\r\n");
    smtp_data
}

fn send_command(
    connection: &mut Connection,
    command: &str,
    expected_code: u16,
) -> Result<Vec<String>, ConnectionProblem> {
    connection.write(format!("{command}\r\n").as_bytes())?;
    read_answer(connection, expected_code)
}

/// Reads the server's answer. Returns its lines without the code in front. It is an error if the code isn't
/// the one that is `expected_code`.
fn read_answer(connection: &mut Connection, expected_code: u16) -> Result<Vec<String>, ConnectionProblem> {
    let mut lines = Vec::new();
    loop {
        let line = String::from_utf8_lossy(&connection.read_line()?).into_owned();
        let (code, rest) = line.split_at_checked(3).unwrap_or((&line, ""));
        lines.push(rest.get(1..).unwrap_or_default().to_owned());
        if !rest.starts_with('-') {
            let is_expected = code.parse() == Ok(expected_code) || expected_code == 250 && code == "251";
            return if is_expected { Ok(lines) } else { Err(ConnectionProblem::Refused(lines.join(" "))) };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mail_parser::MessageParser;

    fn person(name: &str, addr: &str) -> Person {
        Person { name: name.into(), address: addr.into() }
    }

    fn original() -> OriginalMail {
        OriginalMail {
            subject: "Lunch".into(),
            from: vec![person("Ada Made-up", "ada@example.org")],
            to: vec![person("", "Me@example.org"), person("Bo", "bo@example.org")],
            cc: vec![person("", "ada@example.org"), person("", "cy@example.org")],
            text: "At noon?\n\nAda".into(),
            message_id: "2@example.org".into(),
            references: vec!["1@example.org".into()],
            ..OriginalMail::default()
        }
    }

    fn make_draft(kind: DraftKind) -> Draft {
        let english = serde_json::json!({"text": {"on_wrote": "On {when}, {who} wrote:", "forwarded_message": "Forwarded"}});
        let english = english.as_object().cloned().unwrap_or_default();
        let texts = Texts::new("en", &english, &english);
        let date_time_format = DateTimeFormat::new(&Default::default(), &Default::default());
        Draft::from_original(kind, &original(), "me@example.org", &texts, &date_time_format)
    }

    #[test]
    fn a_reply_without_the_original_goes_to_others_on_one_line() {
        let to = |reply_to: &str| {
            let headers = format!("From: Di <di@example.org>\r\nReply-To: {reply_to}\r\n\r\n");
            let (mail, _) = MailSummary::read_with_cc(1, &[], headers.as_bytes());
            Draft::reply_without_original(&mail, "me@example.org", "INBOX", String::new()).to
        };
        assert_eq!(to("Me <ME@example.org>, bo@example.org"), "bo@example.org");
        assert_eq!(to("me@example.org"), "me@example.org", "there is nobody else");
        assert_eq!(to("=?utf-8?Q?Bo=0D=0ABcc:_x?= <bo@example.org>"), "\"Bo Bcc: x\" <bo@example.org>");
    }

    #[test]
    fn replies_and_a_forward() {
        let reply = make_draft(DraftKind::Reply);
        assert_eq!((reply.to.as_str(), reply.cc.as_str()), ("Ada Made-up <ada@example.org>", ""));
        assert_eq!((reply.subject.as_str(), reply.in_reply_to.as_str()), ("Re: Lunch", "2@example.org"));
        assert!(reply.body.ends_with("Ada Made-up wrote:\n> At noon?\n>\n> Ada\n"), "{}", reply.body);
        assert_eq!(reply.references, ["1@example.org", "2@example.org"]);
        assert_eq!(make_draft(DraftKind::ReplyAll).cc, "Bo <bo@example.org>, cy@example.org");
        let forward = make_draft(DraftKind::Forward);
        assert_eq!((forward.subject.as_str(), forward.to.as_str()), ("Fwd: Lunch", ""));
        assert_eq!(add_subject_prefix("Re: ", &["re:", "sv:"], "SV: Lunch"), "SV: Lunch");
    }

    #[test]
    fn what_is_sent_is_read_the_same() {
        let make_server = |host: &str| crate::account::Server {
            host: host.into(),
            port: 1,
            user: "me".into(),
            starts_with_tls: true,
        };
        let account =
            Account::made_up_account("Åsa Öberg <me@example.org>", make_server("a"), make_server("b"));
        let mut draft = make_draft(DraftKind::ReplyAll);
        draft.subject = "Hej på dig\r\nBcc: x@example.org".into();
        draft.body = "Hej!\n.\nen rad\n".into();
        let mail = draft.build_mail(&account, new_message_id(&account)).expect("a mail");
        let message = MessageParser::default().parse(&mail).expect("it's read");
        assert_eq!(message.subject(), Some("Hej på dig Bcc: x@example.org"));
        assert_eq!(message.from().and_then(|addresses| addresses.first()?.name()), Some("Åsa Öberg"));
        assert_eq!(
            message.body_text(0).as_deref().map(|text| text.replace("\r\n", "\n")),
            Some("Hej!\n.\nen rad\n".into())
        );
        assert_eq!(message.references().map(|ids| ids.iter().len()), Some(2));
        assert!(message.bcc().is_none());
    }

    #[test]
    fn a_saved_draft_goes_on_as_it_was() {
        let make_server = |host: &str| crate::account::Server {
            host: host.into(),
            port: 1,
            user: "me".into(),
            starts_with_tls: true,
        };
        let account = Account::made_up_account("me@example.org", make_server("a"), make_server("b"));
        let (mut draft, id) = (make_draft(DraftKind::ReplyAll), new_draft_id(&account));
        draft.body = "Hej på dig!\n\n> At noon?".into();
        let saved =
            OriginalMail::read(&draft.build_mail(&account, id.clone()).expect("a mail")).expect("it's read");
        assert!(
            saved.message_id == id
                && is_saved_by_pill(&saved.message_id)
                && !is_saved_by_pill(&new_message_id(&account))
        );
        assert_eq!(Draft::from_saved(saved, Vec::new()), draft);
        // Nothing has to be filled in yet.
        let body_only_draft = Draft { body: "Only this".into(), ..Draft::default() };
        let saved = OriginalMail::read(&body_only_draft.build_mail(&account, id).expect("a mail"))
            .expect("it's read");
        assert_eq!(Draft::from_saved(saved, Vec::new()), body_only_draft);
    }

    #[test]
    fn a_dot_alone_is_not_the_end() {
        assert_eq!(to_smtp_data(b"a\n.\r\n..b\n"), b"a\r\n..\r\n...b\r\n.\r\n");
    }
}
