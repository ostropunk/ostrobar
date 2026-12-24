//! The parts of IMAP that the pill uses (RFC 9051 and older versions). It sends one command at a time and
//! reads the server's answers.

use crate::{
    account::Server,
    wire::{Trouble, Wire},
};
use std::time::{Duration, Instant};

/// A part of an answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Part {
    /// A word, a number or a flag, such as "NIL" or "BODY[]".
    Word(String),
    /// A text in quotes, or one that was sent with its length first.
    Text(Vec<u8>),
    List(Vec<Self>),
}

impl Part {
    pub fn text(&self) -> String {
        match self {
            Self::Word(word) => word.clone(),
            Self::Text(text) => String::from_utf8_lossy(text).into_owned(),
            Self::List(_) => String::new(),
        }
    }

    pub fn list(&self) -> &[Self] {
        if let Self::List(all) = self { all } else { &[] }
    }

    pub fn is(&self, word: &str) -> bool {
        matches!(self, Self::Word(its) if its.eq_ignore_ascii_case(word))
    }
}

/// Returns the part that comes after a certain word, such as the list in "FLAGS (…)".
pub fn after<'a>(parts: &'a [Part], word: &str) -> Option<&'a Part> {
    parts.iter().position(|part| part.is(word)).and_then(|at| parts.get(at + 1))
}

/// A piece of a command.
#[derive(Debug, Clone, Copy)]
pub enum Say<'a> {
    Plain(&'a str),
    /// Something that the user has written, or that may contain special characters. Its length is sent first,
    /// and then the bytes as they are.
    Own(&'a [u8]),
}

pub struct Imap {
    wire: Wire,
    count: u32,
    can: Vec<String>,
    /// The folder that is open, and whether it is open for changes.
    open: Option<(String, bool)>,
    /// New mail has come since this was last set to false. The server can say so in its answer to any
    /// command.
    pub has_more: bool,
}

/// Puts a folder's name in quotes, for a command.
pub fn quoted(name: &str) -> String {
    format!("\"{}\"", name.replace('\\', "\\\\").replace('"', "\\\""))
}

impl Imap {
    /// Connects and logs in. `quiet` is how long the server may be silent, in seconds.
    pub fn connect(server: &Server, password: &str, quiet: u32) -> Result<Self, Trouble> {
        let mut wire = Wire::connect(server, quiet)?;
        let greeting = String::from_utf8_lossy(&wire.line()?).into_owned();
        if !greeting.starts_with("* OK") && !greeting.starts_with("* PREAUTH") {
            return Err(Trouble::Refused(greeting));
        }
        let mut new = Self { wire, count: 0, can: Vec::new(), open: None, has_more: false };
        if !server.tls {
            // The password must never be sent before the connection is encrypted.
            new.run("STARTTLS")?;
            new.wire = new.wire.secured(server)?;
        }
        new.command(&[
            Say::Plain("LOGIN "),
            Say::Own(server.user.as_bytes()),
            Say::Plain(" "),
            Say::Own(password.as_bytes()),
        ])?;
        let can = new.run("CAPABILITY")?;
        new.can = can.iter().flatten().map(|part| part.text().to_uppercase()).collect();
        Ok(new)
    }

    pub fn can(&self, what: &str) -> bool {
        self.can.iter().any(|one| one == what)
    }

    pub fn run(&mut self, command: &str) -> Result<Vec<Vec<Part>>, Trouble> {
        self.command(&[Say::Plain(command)])
    }

    /// Runs a command. Returns the server's answers up to the end of the command, each as a list of parts
    /// without the star in front.
    pub fn command(&mut self, command: &[Say]) -> Result<Vec<Vec<Part>>, Trouble> {
        self.count += 1;
        let tag = format!("a{}", self.count);
        let mut all = Vec::new();
        let mut line = format!("{tag} ").into_bytes();
        for part in command {
            match part {
                Say::Plain(plain) => line.extend(plain.bytes()),
                Say::Own(own) => {
                    line.extend(format!("{{{}}}\r\n", own.len()).bytes());
                    self.wire.write(&std::mem::take(&mut line))?;
                    // The server says when it is ready for the rest, or refuses the command already here.
                    if !self.hear(&tag, &mut all, true)? {
                        return Err(Trouble::Lost("the server didn't wait".into()));
                    }
                    line.extend(*own);
                }
            }
        }
        line.extend(b"\r\n");
        self.wire.write(&line)?;
        self.hear(&tag, &mut all, false)?;
        Ok(all)
    }

    /// Reads answers until the command has ended, and then returns false. With `ready`, it also stops when
    /// the server waits for the rest of the command, and then returns true.
    fn hear(&mut self, tag: &str, all: &mut Vec<Vec<Part>>, ready: bool) -> Result<bool, Trouble> {
        loop {
            let (first, rest, said) = self.answer()?;
            match first.as_str() {
                "*" => {
                    if rest.first().is_some_and(|part| part.is("BYE")) {
                        return Err(Trouble::Lost(said));
                    }
                    self.has_more |= rest.get(1).is_some_and(|what| what.is("EXISTS"));
                    all.push(rest);
                }
                "+" if ready => return Ok(true),
                "+" => {}
                its if its == tag => {
                    let said = said.trim().to_owned();
                    return match rest.first() {
                        Some(part) if part.is("OK") => Ok(false),
                        _ => Err(Trouble::Refused(said.split_once(' ').map_or(said.clone(), |s| s.1.into()))),
                    };
                }
                _ => {}
            }
        }
    }

    /// Reads a whole answer. Returns its first word, its parts, and the first line without that word.
    fn answer(&mut self) -> Result<(String, Vec<Part>, String), Trouble> {
        let mut reader = Reader::default();
        let mut line = self.wire.line()?;
        let whole = String::from_utf8_lossy(&line).into_owned();
        let (first, said) = whole.split_once(' ').unwrap_or((whole.as_str(), ""));
        let mut start = first.len();
        // A status is a text for people, so only its first word is read.
        let status = ["OK", "NO", "BAD", "BYE"].iter().any(|one| {
            said.get(..one.len()).is_some_and(|s| s.eq_ignore_ascii_case(one))
                && said.as_bytes().get(one.len()).is_none_or(|b| *b == b' ')
        });
        if status || first == "+" {
            let word = said.split(' ').next().unwrap_or_default();
            return Ok((first.into(), vec![Part::Word(word.into())], said.into()));
        }
        loop {
            let length = literal(&line);
            let end = length.map_or(line.len(), |(at, _)| at);
            reader.read(line.get(start..end).unwrap_or_default());
            let Some((_, length)) = length else { break };
            reader.push(Part::Text(self.wire.bytes(length)?));
            line = self.wire.line()?;
            start = 0;
        }
        Ok((first.into(), reader.done(), said.into()))
    }

    /// Opens a folder. Without `change` it is only opened for reading, so that nothing is marked as read. A
    /// folder that is already open for changes can be used for both.
    pub fn select(&mut self, folder: &str, change: bool) -> Result<(), Trouble> {
        if self.open.as_ref().is_some_and(|(open, changes)| open == folder && (*changes || !change)) {
            return Ok(());
        }
        self.open = None;
        self.run(&format!("{} {}", if change { "SELECT" } else { "EXAMINE" }, quoted(folder)))?;
        self.open = Some((folder.into(), change));
        Ok(())
    }

    /// Opens a folder to see what is in it now. If the folder is already open, the server might otherwise
    /// search only the mail it knew about before, so it is first asked for news.
    pub fn look_in(&mut self, folder: &str) -> Result<(), Trouble> {
        if self.open.as_ref().is_some_and(|(open, _)| open == folder) {
            return self.run("NOOP").map(drop);
        }
        self.select(folder, false)
    }

    /// Searches the open folder. Returns the numbers (UID) of the mails, with the newest first.
    pub fn search(&mut self, what: &[Say]) -> Result<Vec<u32>, Trouble> {
        let mut command = vec![Say::Plain("UID SEARCH ")];
        command.extend(what);
        let all = self.command(&command)?;
        let found = all.iter().filter(|one| one.first().is_some_and(|part| part.is("SEARCH")));
        let mut all: Vec<u32> =
            found.flat_map(|one| &one[1..]).filter_map(|n| n.text().parse().ok()).collect();
        all.sort_unstable_by(|a, b| b.cmp(a));
        Ok(all)
    }

    /// Saves a mail in a folder. `flags` are the marks it gets, such as "\\Seen".
    pub fn save(&mut self, folder: &str, flags: &str, mail: &[u8]) -> Result<(), Trouble> {
        let command = format!("APPEND {} ({flags}) ", quoted(folder));
        self.command(&[Say::Plain(&command), Say::Own(mail)]).map(drop)
    }

    /// Returns the numbers of the mails in a folder that have this Message-ID.
    pub fn with_id(&mut self, folder: &str, id: &str) -> Result<Vec<u32>, Trouble> {
        self.look_in(folder)?;
        self.search(&[Say::Plain("HEADER Message-ID "), Say::Own(id.as_bytes())])
    }

    /// Saves a mail again, after the connection was lost the first time. The server may have saved it then
    /// without being able to say so, so this first looks for its Message-ID.
    pub fn save_if_missing(
        &mut self,
        folder: &str,
        flags: &str,
        mail: &[u8],
        id: &str,
    ) -> Result<(), Trouble> {
        match self.with_id(folder, id) {
            Ok(found) if !found.is_empty() => Ok(()),
            Err(Trouble::Lost(why)) => Err(Trouble::Lost(why)),
            // A server that can't look for it must still get the mail. Twice is better than not at all.
            Ok(_) | Err(Trouble::Refused(_)) => self.save(folder, flags, mail),
        }
    }

    /// Waits until something changes in the open folder, or until the time `longest` has passed. If
    /// `has_more` is already true, it doesn't wait. After each `sign`, the server has to answer, because a
    /// lost connection isn't noticed otherwise, for example after the computer has been asleep.
    pub fn wait(&mut self, longest: Duration, sign: Duration) -> Result<(), Trouble> {
        let until = Instant::now() + longest;
        while !self.has_more && Instant::now() < until {
            if self.idle(sign)? {
                break;
            }
        }
        Ok(())
    }

    /// Waits for a change, but no longer than `longest`. Returns whether something changed.
    fn idle(&mut self, longest: Duration) -> Result<bool, Trouble> {
        self.count += 1;
        let (tag, until) = (format!("a{}", self.count), Instant::now() + longest);
        self.wire.write(format!("{tag} IDLE\r\n").as_bytes())?;
        let mut has_changed = false;
        while !has_changed && self.wire.hears(until.saturating_duration_since(Instant::now()))? {
            let (first, rest, said) = self.answer()?;
            if first == tag {
                return Err(Trouble::Refused(said));
            }
            if first == "*" && rest.first().is_some_and(|part| part.is("BYE")) {
                return Err(Trouble::Lost(said));
            }
            has_changed = is_change(&rest);
        }
        self.wire.write(b"DONE\r\n")?;
        let mut last = Vec::new();
        self.hear(&tag, &mut last, false)?;
        Ok(has_changed || last.iter().any(|one| is_change(one)))
    }
}

/// Whether the answer says that the folder has changed, such as "3 EXISTS".
fn is_change(answer: &[Part]) -> bool {
    answer.get(1).is_some_and(|what| ["EXISTS", "EXPUNGE", "FETCH", "RECENT"].iter().any(|one| what.is(one)))
}

/// Checks whether a line ends with the length of what comes next, such as "… {123}". Returns where that
/// starts in the line, and the length.
fn literal(line: &[u8]) -> Option<(usize, usize)> {
    let inside = line.strip_suffix(b"}")?;
    let at = inside.iter().rposition(|b| *b == b'{')?;
    let number = std::str::from_utf8(&inside[at + 1..]).ok()?;
    Some((at, number.trim_end_matches('+').parse().ok()?))
}

/// How many lists can be inside each other. No real answer comes near this. Without a limit, an answer with
/// far too many would use up the stack and crash the pill.
const DEEPEST: usize = 100;

/// Splits an answer into parts, one piece at a time.
#[derive(Default)]
struct Reader {
    /// The lists that haven't ended yet, with the innermost last.
    open: Vec<Vec<Part>>,
    all: Vec<Part>,
}

impl Reader {
    fn push(&mut self, part: Part) {
        self.open.last_mut().unwrap_or(&mut self.all).push(part);
    }

    fn read(&mut self, line: &[u8]) {
        let mut rest = line.iter().copied().peekable();
        while let Some(one) = rest.next() {
            match one {
                b' ' => {}
                b'(' if self.open.len() < DEEPEST => self.open.push(Vec::new()),
                b'(' => {}
                b')' => {
                    if let Some(list) = self.open.pop() {
                        self.push(Part::List(list));
                    }
                }
                b'"' => {
                    let mut text = Vec::new();
                    while let Some(one) = rest.next() {
                        match one {
                            b'"' => break,
                            b'\\' => text.extend(rest.next()),
                            _ => text.push(one),
                        }
                    }
                    self.push(Part::Text(text));
                }
                _ => {
                    // "BODY[HEADER.FIELDS (FROM TO)]" is a single word.
                    let (mut word, mut inside) = (vec![one], i32::from(one == b'['));
                    while let Some(next) = rest.next_if(|b| inside > 0 || !matches!(b, b' ' | b'(' | b')')) {
                        inside += i32::from(next == b'[') - i32::from(next == b']');
                        word.push(next);
                    }
                    self.push(Part::Word(String::from_utf8_lossy(&word).into_owned()));
                }
            }
        }
    }

    fn done(mut self) -> Vec<Part> {
        while let Some(list) = self.open.pop() {
            self.push(Part::List(list));
        }
        self.all
    }
}

/// Decodes the name of a folder. IMAP has its own way to write other letters than those in English, such as
/// "Skr&AOQ-p" for "Skräp".
pub fn decoded(name: &str) -> String {
    let mut all = String::new();
    let mut rest = name;
    while let Some((before, after)) = rest.split_once('&') {
        all.push_str(before);
        let Some((code, after)) = after.split_once('-') else {
            all.push('&');
            all.push_str(after);
            return all;
        };
        if code.is_empty() {
            all.push('&');
        } else {
            all.push_str(&utf16(code));
        }
        rest = after;
    }
    all + rest
}

fn utf16(code: &str) -> String {
    const SIGNS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+,";
    let (mut bits, mut held, mut units) = (0_u32, 0, Vec::new());
    for sign in code.bytes().filter_map(|b| SIGNS.iter().position(|s| *s == b)) {
        bits = bits << 6 | sign as u32;
        held += 6;
        if held >= 16 {
            held -= 16;
            units.push((bits >> held) as u16);
            bits &= (1 << held) - 1;
        }
    }
    String::from_utf16_lossy(&units)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        io::{BufRead, BufReader, Write},
        net::TcpListener,
        thread,
    };

    fn read(line: &str) -> Vec<Part> {
        let mut reader = Reader::default();
        reader.read(line.as_bytes());
        reader.done()
    }

    #[test]
    fn an_answer_is_taken_apart() {
        let all =
            read(r#"3 FETCH (UID 7 FLAGS (\Seen $Label) BODY[HEADER.FIELDS (FROM TO)] "a \"b\"" X NIL)"#);
        assert!(all[0].is("3") && all[1].is("fetch"));
        let parts = all[2].list();
        assert_eq!(after(parts, "UID").map(Part::text).as_deref(), Some("7"));
        assert_eq!(after(parts, "FLAGS").map(|f| f.list().len()), Some(2));
        assert_eq!(after(parts, "BODY[HEADER.FIELDS (FROM TO)]").map(Part::text).as_deref(), Some("a \"b\""));
        assert_eq!(read("(a (b").len(), 1);
    }

    #[test]
    fn a_length_at_the_end() {
        assert_eq!(literal(b"BODY[] {12}"), Some((7, 12)));
        assert_eq!(literal(b"BODY[] {12+}"), Some((7, 12)));
        assert!(literal(b"{a}").is_none() && literal(b"x}").is_none());
    }

    /// Starts a server that is silent, except that it answers each line it gets with the next text in `says`.
    fn waiting(says: &'static [&'static str]) -> (Imap, thread::JoinHandle<Vec<String>>) {
        let listens = TcpListener::bind("127.0.0.1:0").expect("a port");
        let port = listens.local_addr().expect("its number").port();
        let server = thread::spawn(move || {
            let (mut to, _) = listens.accept().expect("a connection");
            let from = BufReader::new(to.try_clone().expect("the same"));
            let mut says = says.iter();
            from.lines()
                .map_while(Result::ok)
                .inspect(|_| to.write_all(says.next().unwrap_or(&"").as_bytes()).expect("said"))
                .collect()
        });
        let server_is = Server { host: "127.0.0.1".into(), port, user: String::new(), tls: false };
        let wire = Wire::connect(&server_is, 1).expect("a connection");
        (Imap { wire, count: 0, can: Vec::new(), open: None, has_more: false }, server)
    }

    #[test]
    fn a_quiet_server_is_waited_for() {
        let (mut imap, server) =
            waiting(&["+ idling\r\n", "a1 OK\r\n", "+ idling\r\n* 4 EXISTS\r\n", "a2 OK\r\n"]);
        let began = Instant::now();
        imap.wait(Duration::from_secs(20), Duration::from_millis(1300)).expect("it's there all the time");
        assert!(began.elapsed() >= Duration::from_millis(1300) && began.elapsed() < Duration::from_secs(10));
        drop(imap);
        assert_eq!(server.join().expect("heard"), ["a1 IDLE", "DONE", "a2 IDLE", "DONE"]);
    }

    #[test]
    fn what_changes_while_it_ends_counts() {
        let (mut imap, _server) = waiting(&["+ idling\r\n", "* 5 EXISTS\r\na1 OK\r\n"]);
        assert!(imap.idle(Duration::from_millis(50)).expect("it's there"));
    }

    #[test]
    fn mail_that_comes_during_a_search_isnt_waited_for() {
        let (mut imap, _server) = waiting(&["* SEARCH 4\r\n* 5 EXISTS\r\na1 OK\r\n"]);
        assert_eq!(imap.search(&[Say::Plain("ALL")]).expect("found"), [4]);
        let began = Instant::now();
        imap.wait(Duration::from_secs(20), Duration::from_secs(20)).expect("not asked");
        assert!(imap.has_more && began.elapsed() < Duration::from_secs(5));
    }

    #[test]
    fn a_mail_is_saved_again_only_if_it_is_missing() {
        let looks = ["a1 EXAMINE \"Sent\"", "a2 UID SEARCH HEADER Message-ID {3}", "1@x"];
        let saves = ["a3 APPEND \"Sent\" (\\Seen) {4}", "mail"];
        let heard = |says| {
            let (mut imap, server) = waiting(says);
            imap.save_if_missing("Sent", "\\Seen", b"mail", "1@x").expect("saved");
            drop(imap);
            server.join().expect("heard")
        };
        assert_eq!(heard(&["a1 OK\r\n", "+ go on\r\n", "* SEARCH 4\r\na2 OK\r\n"]), looks);
        let missing =
            heard(&["a1 OK\r\n", "+ go on\r\n", "* SEARCH\r\na2 OK\r\n", "+ go on\r\n", "a3 OK\r\n"]);
        assert_eq!(missing, [&looks[..], &saves].concat());
        let refused = heard(&["a1 OK\r\n", "+ go on\r\n", "a2 BAD no\r\n", "+ go on\r\n", "a3 OK\r\n"]);
        assert_eq!(refused, [&looks[..], &saves].concat());
    }

    #[test]
    fn a_connection_that_is_gone_is_noticed() {
        let (mut imap, _server) = waiting(&["+ idling\r\n"]);
        assert!(matches!(
            imap.wait(Duration::from_secs(20), Duration::from_millis(50)),
            Err(Trouble::Lost(_))
        ));
    }

    #[test]
    fn a_folders_name() {
        assert_eq!(decoded("Skr&AOQ-p"), "Skräp");
        assert_eq!(decoded("A &- B &2D3cyA-"), "A & B \u{1f4c8}");
        assert_eq!(quoted(r#"a"b\"#), r#""a\"b\\""#);
    }

    #[test]
    fn fuzz_an_answer() {
        let one =
            r#"* 3 FETCH (UID 7 FLAGS (\Seen $Label) BODY[HEADER.FIELDS (FROM TO)] "a \"b\"" X NIL) {12}"#;
        let words = [
            "* ",
            "(",
            ")",
            "[",
            "]",
            "{",
            "}",
            "\"",
            "\\",
            " ",
            "NIL",
            "BODY[",
            "{99999999999999999999}",
            "&",
            "-",
            "&AOQ-",
            "&2D3cyA-",
            "é",
        ];
        ostrobar_fuzz::fuzz("imap", &[one, "Skr&AOQ-p"], &words, |input| {
            let mut reader = Reader::default();
            reader.read(input);
            drop(reader.done());
            _ = literal(input);
            _ = decoded(&String::from_utf8_lossy(input));
        });
    }
}
