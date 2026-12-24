//! Mail that the user writes: what an answer contains from the start, and how the mail is sent.

use crate::{
    account::Account,
    model::{Original, Person, people, written},
    wire::{Trouble, Wire},
};
use gio::glib;
use mail_builder::{MessageBuilder, headers::address::Address};
use ostrobar_pill::{Clock, Texts};
use std::{fs, path::PathBuf};

/// The largest total size of the attached files, in bytes. Most servers don't accept more.
const MOST: u64 = 25 * 1024 * 1024;
/// What the Message-ID of a draft that the pill has saved starts with. The pill only removes such drafts, and
/// never one from another mail program, which may have more in it than the pill can show.
const DRAFT: &str = "ostrobar-draft-";
/// How long the server may take to answer, in seconds.
const PATIENCE: u32 = 60;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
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
    pub files: Vec<PathBuf>,
    /// The id of the mail that this one answers. `references` has the ids of the mails before it too.
    pub answers: String,
    pub references: Vec<String>,
    /// The folder and the number of the mail that this one answers, so that it can be marked as answered.
    pub of: Option<(String, u32)>,
}

/// Why a mail couldn't be sent.
#[derive(Debug, Clone)]
pub enum Unsent {
    Nobody,
    TooBig,
    File(String, String),
    Server(String),
}

/// Creates a Message-ID for a draft that is saved.
pub fn draft_id(account: &Account) -> String {
    format!("{DRAFT}{}", new_id(account))
}

pub fn is_own_draft(id: &str) -> bool {
    id.starts_with(DRAFT)
}

fn new_id(account: &Account) -> String {
    let own = account.address();
    let host = own.rsplit_once('@').map_or("localhost", |at| at.1);
    format!("{}@{host}", glib::uuid_string_random())
}

impl Draft {
    /// Returns a saved draft, to go on writing it. Its attachments have been saved as `files`.
    pub fn again(saved: Original, files: Vec<PathBuf>) -> Self {
        Self {
            to: written(&saved.to),
            cc: written(&saved.cc),
            subject: saved.subject,
            body: saved.text,
            files,
            answers: saved.answers,
            references: saved.references,
            of: None,
        }
    }

    /// Creates an answer to a mail, or a copy of it to forward.
    pub fn of(kind: Kind, original: &Original, own: &str, words: &Texts, clock: &Clock) -> Self {
        let t = |key: &str| words.t(key, &[]);
        let when = format!("{} {}", clock.date(original.date), clock.time(original.date));
        if kind == Kind::Forward {
            let head = format!(
                "\n\n---------- {} ----------\n{}: {}\n{}: {when}\n{}: {}\n{}: {}\n\n",
                t("forwarded_message"),
                t("from_2"),
                written(&original.from),
                t("date"),
                t("subject"),
                original.subject,
                t("to_2"),
                written(&original.to),
            );
            let subject = headed("Fwd: ", &["fwd:", "fw:", "vb:"], &original.subject);
            return Self { subject, body: head + &original.text, ..Self::default() };
        }
        let asked = if original.reply_to.is_empty() { &original.from } else { &original.reply_to };
        let is_own = |one: &Person| one.addr.eq_ignore_ascii_case(own);
        let mut to: Vec<_> = asked.iter().filter(|one| !is_own(one)).cloned().collect();
        if to.is_empty() {
            to.clone_from(asked);
        }
        let mut cc: Vec<Person> = Vec::new();
        if kind == Kind::ReplyAll {
            for one in original.to.iter().chain(&original.cc).filter(|one| !is_own(one)) {
                let same = |other: &Person| other.addr.eq_ignore_ascii_case(&one.addr);
                if !to.iter().chain(&cc).any(same) {
                    cc.push(one.clone());
                }
            }
        }
        let who = original.from.first().map_or("?", Person::who);
        let wrote = words.t("on_wrote", &[("when", when.as_str().into()), ("who", who.into())]);
        let line = |line: &str| if line.is_empty() { ">".to_owned() } else { format!("> {line}") };
        let quoted: Vec<_> = original.text.lines().map(line).collect();
        let mut references = original.references.clone();
        references.extend(Some(original.id.clone()).filter(|id| !id.is_empty()));
        Self {
            to: written(&to),
            cc: written(&cc),
            subject: headed("Re: ", &["re:", "sv:"], &original.subject),
            body: format!("\n\n{wrote}\n{}\n", quoted.join("\n")),
            answers: original.id.clone(),
            references,
            ..Self::default()
        }
    }

    /// Whether there is nothing in the draft that would be lost if it were thrown away.
    pub fn is_empty(&self) -> bool {
        self.files.is_empty()
            && [&self.to, &self.cc, &self.subject, &self.body].iter().all(|s| s.trim().is_empty())
    }

    pub fn recipients(&self) -> Vec<Person> {
        people(&format!("{}, {}", self.to, self.cc))
    }

    /// Builds the mail as it is sent or saved. `id` is its Message-ID.
    pub fn build(&self, account: &Account, id: String) -> Result<Vec<u8>, Unsent> {
        let address = |all: Vec<Person>| {
            let one =
                |one: Person| Address::new_address(Some(one.name).filter(|name| !name.is_empty()), one.addr);
            Address::new_list(all.into_iter().map(one).collect())
        };
        let mut mail = MessageBuilder::new()
            .from(address(people(&account.from)))
            .subject(self.subject.split_whitespace().collect::<Vec<_>>().join(" "))
            .message_id(id)
            .text_body(self.body.replace("\r\n", "\n"));
        let (to, cc) = (people(&self.to), people(&self.cc));
        if !to.is_empty() {
            mail = mail.to(address(to));
        }
        if !cc.is_empty() {
            mail = mail.cc(address(cc));
        }
        if !self.answers.is_empty() {
            mail = mail.in_reply_to(self.answers.clone()).references(self.references.clone());
        }
        let mut size = 0;
        for path in &self.files {
            let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
            size += fs::metadata(path).map_or(0, |its| its.len());
            if size > MOST {
                return Err(Unsent::TooBig);
            }
            let all = fs::read(path).map_err(|e| Unsent::File(name.clone(), e.to_string()))?;
            let (kind, _) = gio::content_type_guess(Some(path), None::<&[u8]>);
            mail = mail.attachment(kind.to_string(), name, all);
        }
        mail.write_to_vec().map_err(|e| Unsent::Server(e.to_string()))
    }

    /// Sends the mail, and returns it so that it can be saved among the sent mail. It can take a while.
    pub fn send(&self, account: &Account, password: &str) -> Result<Vec<u8>, Unsent> {
        let to = self.recipients();
        if to.is_empty() {
            return Err(Unsent::Nobody);
        }
        let mail = self.build(account, new_id(account))?;
        deliver(account, password, &to, &mail).map_err(|e| Unsent::Server(e.to_string()))?;
        Ok(mail)
    }
}

/// Puts "Re: " or "Fwd: " before the subject, unless it already starts with something like it.
fn headed(head: &str, like: &[&str], subject: &str) -> String {
    let low = subject.to_lowercase();
    if like.iter().any(|one| low.starts_with(one)) { subject.into() } else { format!("{head}{subject}") }
}

/// Sends the mail with SMTP (RFC 5321).
fn deliver(account: &Account, password: &str, to: &[Person], mail: &[u8]) -> Result<(), Trouble> {
    // The server asks for the name of this computer. It doesn't need to know it, so it gets this address
    // instead.
    const HELLO: &str = "EHLO [127.0.0.1]";
    let server = &account.smtp;
    let mut wire = Wire::connect(server, PATIENCE)?;
    hear(&mut wire, 220)?;
    let mut can = say(&mut wire, HELLO, 250)?;
    if !server.tls {
        say(&mut wire, "STARTTLS", 220)?;
        wire = wire.secured(server)?;
        can = say(&mut wire, HELLO, 250)?;
    }
    let ways = can.iter().find_map(|line| line.to_uppercase().strip_prefix("AUTH ").map(ToOwned::to_owned));
    let ways = ways.unwrap_or_default();
    if ways.split(' ').any(|way| way == "LOGIN") && !ways.split(' ').any(|way| way == "PLAIN") {
        say(&mut wire, "AUTH LOGIN", 334)?;
        say(&mut wire, &glib::base64_encode(server.user.as_bytes()), 334)?;
        say(&mut wire, &glib::base64_encode(password.as_bytes()), 235)?;
    } else {
        let secret = format!("\0{}\0{password}", server.user);
        say(&mut wire, &format!("AUTH PLAIN {}", glib::base64_encode(secret.as_bytes())), 235)?;
    }
    say(&mut wire, &format!("MAIL FROM:<{}>", account.address()), 250)?;
    for one in to {
        say(&mut wire, &format!("RCPT TO:<{}>", one.addr), 250)?;
    }
    say(&mut wire, "DATA", 354)?;
    wire.write(&stuffed(mail))?;
    hear(&mut wire, 250)?;
    // The mail has been sent, whatever the server answers here.
    let _ = say(&mut wire, "QUIT", 221);
    Ok(())
}

/// Prepares the mail for SMTP. Each line ends with CR and LF, and a dot at the start of a line is doubled. A
/// line with only a dot is the end of the mail.
fn stuffed(mail: &[u8]) -> Vec<u8> {
    let mut all = Vec::with_capacity(mail.len() + mail.len() / 40);
    let mail = mail.strip_suffix(b"\n").unwrap_or(mail);
    for line in mail.split(|b| *b == b'\n') {
        let line = line.strip_suffix(b"\r").unwrap_or(line);
        if line.starts_with(b".") {
            all.push(b'.');
        }
        all.extend(line);
        all.extend(b"\r\n");
    }
    all.extend(b".\r\n");
    all
}

fn say(wire: &mut Wire, what: &str, wanted: u16) -> Result<Vec<String>, Trouble> {
    wire.write(format!("{what}\r\n").as_bytes())?;
    hear(wire, wanted)
}

/// Reads the server's answer. Returns its lines without the code in front. It is an error if the code isn't
/// the one that is `wanted`.
fn hear(wire: &mut Wire, wanted: u16) -> Result<Vec<String>, Trouble> {
    let mut all = Vec::new();
    loop {
        let line = String::from_utf8_lossy(&wire.line()?).into_owned();
        let (code, rest) = line.split_at_checked(3).unwrap_or((&line, ""));
        all.push(rest.get(1..).unwrap_or_default().to_owned());
        if !rest.starts_with('-') {
            let right = code.parse() == Ok(wanted) || wanted == 250 && code == "251";
            return if right { Ok(all) } else { Err(Trouble::Refused(all.join(" "))) };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mail_parser::MessageParser;

    fn person(name: &str, addr: &str) -> Person {
        Person { name: name.into(), addr: addr.into() }
    }

    fn original() -> Original {
        Original {
            subject: "Lunch".into(),
            from: vec![person("Ada Made-up", "ada@example.org")],
            to: vec![person("", "Me@example.org"), person("Bo", "bo@example.org")],
            cc: vec![person("", "ada@example.org"), person("", "cy@example.org")],
            text: "At noon?\n\nAda".into(),
            id: "2@example.org".into(),
            references: vec!["1@example.org".into()],
            ..Original::default()
        }
    }

    fn draft(kind: Kind) -> Draft {
        let english = serde_json::json!({"text": {"on_wrote": "On {when}, {who} wrote:", "forwarded_message": "Forwarded"}});
        let english = english.as_object().cloned().unwrap_or_default();
        let words = Texts::new("en", &english, &english);
        let clock = Clock::new(&Default::default(), &Default::default());
        Draft::of(kind, &original(), "me@example.org", &words, &clock)
    }

    #[test]
    fn an_answer() {
        let one = draft(Kind::Reply);
        assert_eq!((one.to.as_str(), one.cc.as_str()), ("Ada Made-up <ada@example.org>", ""));
        assert_eq!((one.subject.as_str(), one.answers.as_str()), ("Re: Lunch", "2@example.org"));
        assert!(one.body.ends_with("Ada Made-up wrote:\n> At noon?\n>\n> Ada\n"), "{}", one.body);
        assert_eq!(one.references, ["1@example.org", "2@example.org"]);
        assert_eq!(draft(Kind::ReplyAll).cc, "Bo <bo@example.org>, cy@example.org");
        let forward = draft(Kind::Forward);
        assert_eq!((forward.subject.as_str(), forward.to.as_str()), ("Fwd: Lunch", ""));
        assert_eq!(headed("Re: ", &["re:", "sv:"], "SV: Lunch"), "SV: Lunch");
    }

    #[test]
    fn what_is_sent_is_read_the_same() {
        let server =
            |host: &str| crate::account::Server { host: host.into(), port: 1, user: "me".into(), tls: true };
        let account = Account::made_up("Åsa Öberg <me@example.org>", server("a"), server("b"));
        let mut draft = draft(Kind::ReplyAll);
        draft.subject = "Hej på dig\r\nBcc: x@example.org".into();
        draft.body = "Hej!\n.\nen rad\n".into();
        let mail = draft.build(&account, new_id(&account)).expect("a mail");
        let read = MessageParser::default().parse(&mail).expect("it's read");
        assert_eq!(read.subject(), Some("Hej på dig Bcc: x@example.org"));
        assert_eq!(read.from().and_then(|f| f.first()?.name()), Some("Åsa Öberg"));
        assert_eq!(
            read.body_text(0).as_deref().map(|text| text.replace("\r\n", "\n")),
            Some("Hej!\n.\nen rad\n".into())
        );
        assert_eq!(read.references().map(|all| all.iter().len()), Some(2));
        assert!(read.bcc().is_none());
    }

    #[test]
    fn a_saved_draft_goes_on_as_it_was() {
        let server =
            |host: &str| crate::account::Server { host: host.into(), port: 1, user: "me".into(), tls: true };
        let account = Account::made_up("me@example.org", server("a"), server("b"));
        let (mut draft, id) = (draft(Kind::ReplyAll), draft_id(&account));
        draft.body = "Hej på dig!\n\n> At noon?".into();
        let saved = Original::read(&draft.build(&account, id.clone()).expect("a mail")).expect("it's read");
        assert!(saved.id == id && is_own_draft(&saved.id) && !is_own_draft(&new_id(&account)));
        assert_eq!(Draft::again(saved, Vec::new()), draft);
        // Nothing has to be filled in yet.
        let bare = Draft { body: "Only this".into(), ..Draft::default() };
        let saved = Original::read(&bare.build(&account, id).expect("a mail")).expect("it's read");
        assert_eq!(Draft::again(saved, Vec::new()), bare);
    }

    #[test]
    fn a_dot_alone_is_not_the_end() {
        assert_eq!(stuffed(b"a\n.\r\n..b\n"), b"a\r\n..\r\n...b\r\n.\r\n");
    }
}
