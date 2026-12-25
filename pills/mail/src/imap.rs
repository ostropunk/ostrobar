//! The parts of IMAP that the pill uses (RFC 9051 and older versions). It sends one command at a time and
//! reads the server's answers.

use crate::{
    account::Server,
    connection::{Connection, ConnectionProblem},
};
use std::time::{Duration, Instant};

/// A part of an answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AnswerPart {
    /// A word, a number or a flag, such as "NIL" or "BODY[]".
    Word(String),
    /// A text in quotes, or one that was sent with its length first.
    Text(Vec<u8>),
    List(Vec<Self>),
}

impl AnswerPart {
    pub fn text(&self) -> String {
        match self {
            Self::Word(word) => word.clone(),
            Self::Text(text) => String::from_utf8_lossy(text).into_owned(),
            Self::List(_) => String::new(),
        }
    }

    pub fn items(&self) -> &[Self] {
        if let Self::List(items) = self { items } else { &[] }
    }

    pub fn is_word(&self, word: &str) -> bool {
        matches!(self, Self::Word(own_word) if own_word.eq_ignore_ascii_case(word))
    }
}

/// Returns the part that comes after a certain word, such as the list in "FLAGS (…)".
pub fn part_after<'a>(parts: &'a [AnswerPart], word: &str) -> Option<&'a AnswerPart> {
    parts.iter().position(|part| part.is_word(word)).and_then(|index| parts.get(index + 1))
}

/// A piece of a command.
#[derive(Debug, Clone, Copy)]
pub enum CommandPart<'a> {
    Plain(&'a str),
    /// Something that the user has written, or that may contain special characters. Its length is sent first,
    /// and then the bytes as they are.
    Literal(&'a [u8]),
}

pub struct Imap {
    connection: Connection,
    command_count: u32,
    capabilities: Vec<String>,
    /// The folder that is open, and whether it is open for changes.
    open_folder: Option<(String, bool)>,
    /// New mail has come since this was last set to false. The server can say so in its answer to any
    /// command.
    pub has_new_mail: bool,
}

/// The codes (RFC 5530) with which a server says that it can't let anybody in now. They say nothing about the password.
const TEMPORARY_LOGIN_CODES: [&str; 5] = ["UNAVAILABLE", "LIMIT", "INUSE", "SERVERBUG", "CONTACTADMIN"];

/// Whether a server refused a login for a reason that can pass, from its answer, such as `[UNAVAILABLE] Try later`.
fn is_only_for_now(answer: &str) -> bool {
    let code = answer.strip_prefix('[').and_then(|rest| rest.split([']', ' ']).next());
    code.is_some_and(|code| {
        TEMPORARY_LOGIN_CODES.iter().any(|temporary_code| temporary_code.eq_ignore_ascii_case(code))
    })
}

/// Puts a folder's name in quotes, for a command.
pub fn quote_folder_name(name: &str) -> String {
    format!("\"{}\"", name.replace('\\', "\\\\").replace('"', "\\\""))
}

impl Imap {
    /// Connects and logs in. `time_limit_seconds` is how long the server may be silent, in seconds.
    pub fn connect(
        server: &Server,
        password: &str,
        time_limit_seconds: u32,
    ) -> Result<Self, ConnectionProblem> {
        let mut connection = Connection::connect(server, time_limit_seconds)?;
        let greeting = String::from_utf8_lossy(&connection.read_line()?).into_owned();
        if !greeting.starts_with("* OK") && !greeting.starts_with("* PREAUTH") {
            // No password has been sent yet. The server may be too busy, and take the next try.
            return Err(ConnectionProblem::Lost(greeting));
        }
        let mut imap = Self::on_connection(connection);
        if !server.starts_with_tls {
            // The password must never be sent before the connection is encrypted.
            imap.run("STARTTLS")?;
            imap.connection = imap.connection.upgrade_to_tls(server)?;
        }
        imap.log_in(&server.user, password)?;
        // A server that hangs up here gets the password as seldom as one that hangs up during the login.
        let capabilities = imap.run("CAPABILITY").map_err(|problem| match problem {
            ConnectionProblem::Lost(text) => ConnectionProblem::LoginUndecided(text),
            other_problem => other_problem,
        })?;
        imap.capabilities = capabilities.iter().flatten().map(|part| part.text().to_uppercase()).collect();
        Ok(imap)
    }

    fn log_in(&mut self, user: &str, password: &str) -> Result<(), ConnectionProblem> {
        let result = self.run_parts(&[
            CommandPart::Plain("LOGIN "),
            CommandPart::Literal(user.as_bytes()),
            CommandPart::Plain(" "),
            CommandPart::Literal(password.as_bytes()),
        ]);
        result.map(drop).map_err(|problem| match problem {
            ConnectionProblem::Lost(text) => ConnectionProblem::LoginUndecided(text),
            ConnectionProblem::Refused(text) if is_only_for_now(&text) => {
                ConnectionProblem::LoginUndecided(text)
            }
            ConnectionProblem::Refused(text) => ConnectionProblem::LoginRefused(text),
            other_problem => other_problem,
        })
    }

    /// Starts with a connection that has been made, before the login.
    pub fn on_connection(connection: Connection) -> Self {
        Self {
            connection,
            command_count: 0,
            capabilities: Vec::new(),
            open_folder: None,
            has_new_mail: false,
        }
    }

    #[cfg(test)]
    pub fn with_idle(mut self) -> Self {
        self.capabilities.push("IDLE".into());
        self
    }

    pub fn supports(&self, capability: &str) -> bool {
        self.capabilities.iter().any(|known_capability| known_capability == capability)
    }

    pub fn run(&mut self, command: &str) -> Result<Vec<Vec<AnswerPart>>, ConnectionProblem> {
        self.run_parts(&[CommandPart::Plain(command)])
    }

    /// Runs a command. Returns the server's answers up to the end of the command, each as a list of parts
    /// without the star in front.
    pub fn run_parts(&mut self, parts: &[CommandPart]) -> Result<Vec<Vec<AnswerPart>>, ConnectionProblem> {
        self.command_count += 1;
        let tag = format!("a{}", self.command_count);
        let mut answers = Vec::new();
        let mut line = format!("{tag} ").into_bytes();
        for part in parts {
            match part {
                CommandPart::Plain(text) => line.extend(text.bytes()),
                CommandPart::Literal(bytes) => {
                    line.extend(format!("{{{}}}\r\n", bytes.len()).bytes());
                    self.connection.write(&std::mem::take(&mut line))?;
                    // The server says when it is ready for the rest, or refuses the command already here.
                    if !self.read_answers(&tag, &mut answers, true)? {
                        return Err(ConnectionProblem::Lost("the server didn't wait".into()));
                    }
                    line.extend(*bytes);
                }
            }
        }
        line.extend(b"\r\n");
        self.connection.write(&line)?;
        self.read_answers(&tag, &mut answers, false)?;
        Ok(answers)
    }

    /// Reads answers until the command has ended, and then returns false. With `stops_when_ready`, it also stops when
    /// the server waits for the rest of the command, and then returns true.
    fn read_answers(
        &mut self,
        tag: &str,
        answers: &mut Vec<Vec<AnswerPart>>,
        stops_when_ready: bool,
    ) -> Result<bool, ConnectionProblem> {
        loop {
            let (first_word, parts, text) = self.read_answer()?;
            match first_word.as_str() {
                "*" => {
                    if parts.first().is_some_and(|part| part.is_word("BYE")) {
                        return Err(ConnectionProblem::Lost(text));
                    }
                    self.has_new_mail |= parts.get(1).is_some_and(|part| part.is_word("EXISTS"));
                    answers.push(parts);
                }
                "+" if stops_when_ready => return Ok(true),
                "+" => {}
                answer_tag if answer_tag == tag => {
                    let text = text.trim().to_owned();
                    return match parts.first() {
                        Some(part) if part.is_word("OK") => Ok(false),
                        _ => Err(ConnectionProblem::Refused(
                            text.split_once(' ').map_or(text.clone(), |words| words.1.into()),
                        )),
                    };
                }
                _ => {}
            }
        }
    }

    /// Reads a whole answer. Returns its first word, its parts, and the first line without that word.
    fn read_answer(&mut self) -> Result<(String, Vec<AnswerPart>, String), ConnectionProblem> {
        let mut parser = AnswerParser::default();
        let mut line = self.connection.read_line()?;
        let first_line = String::from_utf8_lossy(&line).into_owned();
        let (first_word, text) = first_line.split_once(' ').unwrap_or((first_line.as_str(), ""));
        let mut start = first_word.len();
        // A status is a text for people, so only its first word is read.
        let is_status = ["OK", "NO", "BAD", "BYE"].iter().any(|status_word| {
            text.get(..status_word.len()).is_some_and(|beginning| beginning.eq_ignore_ascii_case(status_word))
                && text.as_bytes().get(status_word.len()).is_none_or(|b| *b == b' ')
        });
        if is_status || first_word == "+" {
            let word = text.split(' ').next().unwrap_or_default();
            return Ok((first_word.into(), vec![AnswerPart::Word(word.into())], text.into()));
        }
        loop {
            let literal = parse_literal_length(&line);
            let end = literal.map_or(line.len(), |(index, _)| index);
            parser.parse_line(line.get(start..end).unwrap_or_default());
            let Some((_, length)) = literal else { break };
            parser.add_part(AnswerPart::Text(self.connection.read_bytes(length)?));
            line = self.connection.read_line()?;
            start = 0;
        }
        Ok((first_word.into(), parser.finish(), text.into()))
    }

    /// Opens a folder. Without `for_changes` it is only opened for reading, so that nothing is marked as read. A
    /// folder that is already open for changes can be used for both.
    pub fn select_folder(&mut self, folder: &str, for_changes: bool) -> Result<(), ConnectionProblem> {
        if self.open_folder.as_ref().is_some_and(|(open_name, allows_changes)| {
            open_name == folder && (*allows_changes || !for_changes)
        }) {
            return Ok(());
        }
        self.open_folder = None;
        self.run(&format!(
            "{} {}",
            if for_changes { "SELECT" } else { "EXAMINE" },
            quote_folder_name(folder)
        ))?;
        self.open_folder = Some((folder.into(), for_changes));
        Ok(())
    }

    /// Opens a folder to see what is in it now. If the folder is already open, the server might otherwise
    /// search only the mail it knew about before, so it is first asked for news.
    pub fn refresh_folder(&mut self, folder: &str) -> Result<(), ConnectionProblem> {
        if self.open_folder.as_ref().is_some_and(|(open_name, _)| open_name == folder) {
            return self.run("NOOP").map(drop);
        }
        self.select_folder(folder, false)
    }

    /// Searches the open folder. Returns the numbers (UID) of the mails, with the newest first.
    pub fn search(&mut self, criteria: &[CommandPart]) -> Result<Vec<u32>, ConnectionProblem> {
        let mut command = vec![CommandPart::Plain("UID SEARCH ")];
        command.extend(criteria);
        let answers = self.run_parts(&command)?;
        let search_answers =
            answers.iter().filter(|answer| answer.first().is_some_and(|part| part.is_word("SEARCH")));
        let mut uids: Vec<u32> = search_answers
            .flat_map(|answer| &answer[1..])
            .filter_map(|part| part.text().parse().ok())
            .collect();
        uids.sort_unstable_by(|a, b| b.cmp(a));
        Ok(uids)
    }

    /// Saves a mail in a folder. `flags` are the marks it gets, such as "\\Seen".
    pub fn save_mail(&mut self, folder: &str, flags: &str, mail: &[u8]) -> Result<(), ConnectionProblem> {
        let command = format!("APPEND {} ({flags}) ", quote_folder_name(folder));
        self.run_parts(&[CommandPart::Plain(&command), CommandPart::Literal(mail)]).map(drop)
    }

    /// Returns the numbers of the mails in a folder that have this Message-ID.
    pub fn find_by_id(&mut self, folder: &str, id: &str) -> Result<Vec<u32>, ConnectionProblem> {
        self.refresh_folder(folder)?;
        self.search(&[CommandPart::Plain("HEADER Message-ID "), CommandPart::Literal(id.as_bytes())])
    }

    /// Saves a mail again, after the connection was lost the first time. The server may have saved it then
    /// without being able to say so, so this first looks for its Message-ID.
    pub fn save_mail_if_missing(
        &mut self,
        folder: &str,
        flags: &str,
        mail: &[u8],
        id: &str,
    ) -> Result<(), ConnectionProblem> {
        match self.find_by_id(folder, id) {
            Ok(uids) if !uids.is_empty() => Ok(()),
            Err(ConnectionProblem::Lost(problem)) => Err(ConnectionProblem::Lost(problem)),
            // A server that can't look for it must still get the mail. Twice is better than not at all.
            Ok(_) | Err(_) => self.save_mail(folder, flags, mail),
        }
    }

    /// Waits until something changes in the open folder, or until the time `max_wait` has passed. If
    /// `has_new_mail` is already true, it doesn't wait. After each `keep_alive_interval`, the server has to
    /// answer, because a lost connection isn't noticed otherwise, for example after the computer has been
    /// asleep.
    pub fn wait_for_change(
        &mut self,
        max_wait: Duration,
        keep_alive_interval: Duration,
    ) -> Result<(), ConnectionProblem> {
        let deadline = Instant::now() + max_wait;
        while !self.has_new_mail && Instant::now() < deadline {
            if self.idle_once(keep_alive_interval)? {
                break;
            }
        }
        Ok(())
    }

    /// Waits for a change, but no longer than `max_wait`. Returns whether something changed.
    fn idle_once(&mut self, max_wait: Duration) -> Result<bool, ConnectionProblem> {
        self.command_count += 1;
        let (tag, deadline) = (format!("a{}", self.command_count), Instant::now() + max_wait);
        self.connection.write(format!("{tag} IDLE\r\n").as_bytes())?;
        let mut has_changed = false;
        while !has_changed
            && self.connection.wait_for_data(deadline.saturating_duration_since(Instant::now()))?
        {
            let (first_word, parts, text) = self.read_answer()?;
            if first_word == tag {
                return Err(ConnectionProblem::Refused(text));
            }
            if first_word == "*" && parts.first().is_some_and(|part| part.is_word("BYE")) {
                return Err(ConnectionProblem::Lost(text));
            }
            has_changed = is_folder_change(&parts);
        }
        self.connection.write(b"DONE\r\n")?;
        let mut last_answers = Vec::new();
        self.read_answers(&tag, &mut last_answers, false)?;
        Ok(has_changed || last_answers.iter().any(|answer| is_folder_change(answer)))
    }
}

/// Whether the answer says that the folder has changed, such as "3 EXISTS".
fn is_folder_change(answer: &[AnswerPart]) -> bool {
    answer
        .get(1)
        .is_some_and(|part| ["EXISTS", "EXPUNGE", "FETCH", "RECENT"].iter().any(|word| part.is_word(word)))
}

/// Checks whether a line ends with the length of what comes next, such as "… {123}". Returns where that
/// starts in the line, and the length.
fn parse_literal_length(line: &[u8]) -> Option<(usize, usize)> {
    let before_brace = line.strip_suffix(b"}")?;
    let brace_index = before_brace.iter().rposition(|b| *b == b'{')?;
    let number = std::str::from_utf8(&before_brace[brace_index + 1..]).ok()?;
    Some((brace_index, number.trim_end_matches('+').parse().ok()?))
}

/// How many lists can be inside each other. No real answer comes near this. Without a limit, an answer with
/// far too many would use up the stack and crash the pill.
const MAX_LIST_DEPTH: usize = 100;

/// Splits an answer into parts, one piece at a time.
#[derive(Default)]
struct AnswerParser {
    /// The lists that haven't ended yet, with the innermost last.
    open_lists: Vec<Vec<AnswerPart>>,
    parts: Vec<AnswerPart>,
}

impl AnswerParser {
    fn add_part(&mut self, part: AnswerPart) {
        self.open_lists.last_mut().unwrap_or(&mut self.parts).push(part);
    }

    fn parse_line(&mut self, line: &[u8]) {
        let mut bytes = line.iter().copied().peekable();
        while let Some(byte) = bytes.next() {
            match byte {
                b' ' => {}
                b'(' if self.open_lists.len() < MAX_LIST_DEPTH => self.open_lists.push(Vec::new()),
                b'(' => {}
                b')' => {
                    if let Some(list) = self.open_lists.pop() {
                        self.add_part(AnswerPart::List(list));
                    }
                }
                b'"' => {
                    let mut text = Vec::new();
                    while let Some(byte) = bytes.next() {
                        match byte {
                            b'"' => break,
                            b'\\' => text.extend(bytes.next()),
                            _ => text.push(byte),
                        }
                    }
                    self.add_part(AnswerPart::Text(text));
                }
                _ => {
                    // "BODY[HEADER.FIELDS (FROM TO)]" is a single word.
                    let (mut word, mut bracket_depth) = (vec![byte], i32::from(byte == b'['));
                    while let Some(next_byte) =
                        bytes.next_if(|b| bracket_depth > 0 || !matches!(b, b' ' | b'(' | b')'))
                    {
                        bracket_depth += i32::from(next_byte == b'[') - i32::from(next_byte == b']');
                        word.push(next_byte);
                    }
                    self.add_part(AnswerPart::Word(String::from_utf8_lossy(&word).into_owned()));
                }
            }
        }
    }

    fn finish(mut self) -> Vec<AnswerPart> {
        while let Some(list) = self.open_lists.pop() {
            self.add_part(AnswerPart::List(list));
        }
        self.parts
    }
}

/// Decodes the name of a folder. IMAP has its own way to write other letters than those in English, such as
/// "Skr&AOQ-p" for "Skräp".
pub fn decode_folder_name(name: &str) -> String {
    let mut decoded_name = String::new();
    let mut rest = name;
    while let Some((before, after)) = rest.split_once('&') {
        decoded_name.push_str(before);
        let Some((code, after)) = after.split_once('-') else {
            decoded_name.push('&');
            decoded_name.push_str(after);
            return decoded_name;
        };
        if code.is_empty() {
            decoded_name.push('&');
        } else {
            decoded_name.push_str(&decode_base64_utf16(code));
        }
        rest = after;
    }
    decoded_name + rest
}

fn decode_base64_utf16(code: &str) -> String {
    const BASE64_LETTERS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+,";
    let (mut bits, mut bit_count, mut units) = (0_u32, 0, Vec::new());
    for letter_value in code.bytes().filter_map(|b| BASE64_LETTERS.iter().position(|letter| *letter == b)) {
        bits = bits << 6 | letter_value as u32;
        bit_count += 6;
        if bit_count >= 16 {
            bit_count -= 16;
            units.push((bits >> bit_count) as u16);
            bits &= (1 << bit_count) - 1;
        }
    }
    String::from_utf16_lossy(&units)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_server;
    use std::thread;

    fn parse(line: &str) -> Vec<AnswerPart> {
        let mut parser = AnswerParser::default();
        parser.parse_line(line.as_bytes());
        parser.finish()
    }

    #[test]
    fn an_answer_is_taken_apart() {
        let parts =
            parse(r#"3 FETCH (UID 7 FLAGS (\Seen $Label) BODY[HEADER.FIELDS (FROM TO)] "a \"b\"" X NIL)"#);
        assert!(parts[0].is_word("3") && parts[1].is_word("fetch"));
        let fetched_parts = parts[2].items();
        assert_eq!(part_after(fetched_parts, "UID").map(AnswerPart::text).as_deref(), Some("7"));
        assert_eq!(part_after(fetched_parts, "FLAGS").map(|flags| flags.items().len()), Some(2));
        assert_eq!(
            part_after(fetched_parts, "BODY[HEADER.FIELDS (FROM TO)]").map(AnswerPart::text).as_deref(),
            Some("a \"b\"")
        );
        assert_eq!(parse("(a (b").len(), 1);
    }

    #[test]
    fn a_length_at_the_end() {
        assert_eq!(parse_literal_length(b"BODY[] {12}"), Some((7, 12)));
        assert_eq!(parse_literal_length(b"BODY[] {12+}"), Some((7, 12)));
        assert!(parse_literal_length(b"{a}").is_none() && parse_literal_length(b"x}").is_none());
    }

    fn start_test_server(answers: &'static [&'static str]) -> (Imap, thread::JoinHandle<Vec<String>>) {
        let (connection, server_thread) = test_server::start(answers);
        (Imap::on_connection(connection), server_thread)
    }

    #[test]
    fn a_refused_password_is_known_from_a_server_that_only_cant_now() {
        const USER: &str = "+ user\r\n";
        const PASSWORD: &str = "+ password\r\n";
        let log_in = |answers| start_test_server(answers).0.log_in("me", "made up");
        assert!(log_in(&[USER, PASSWORD, "a1 OK\r\n"]).is_ok());
        let refused = log_in(&[USER, PASSWORD, "a1 NO wrong password\r\n"]);
        assert!(matches!(&refused, Err(ConnectionProblem::LoginRefused(text)) if text == "wrong password"));
        let log_in_with_answer =
            |last_answer| log_in(Vec::leak::<'static>(vec![USER, PASSWORD, last_answer]));
        for last_answer in [
            "a1 NO [AUTHENTICATIONFAILED] no\r\n",
            "a1 NO [AUTHORIZATIONFAILED] no\r\n",
            "a1 NO [EXPIRED] no\r\n",
            "a1 NO [ALERT] no\r\n",
        ] {
            let result = log_in_with_answer(last_answer);
            assert!(matches!(result, Err(ConnectionProblem::LoginRefused(_))), "{result:?}");
        }
        // Some servers say goodbye instead of refusing a password, and others say nothing. Some are only busy.
        for last_answer in [
            "* BYE too many tries\r\n",
            "",
            "a1 NO [UNAVAILABLE] later\r\n",
            "a1 NO [limit] too many connections\r\n",
            "a1 NO [INUSE] busy\r\n",
            "a1 NO [SERVERBUG] oh\r\n",
            "a1 NO [CONTACTADMIN] ask\r\n",
        ] {
            let result = log_in_with_answer(last_answer);
            assert!(matches!(result, Err(ConnectionProblem::LoginUndecided(_))), "{result:?}");
        }
    }

    #[test]
    fn a_quiet_server_is_waited_for() {
        let (mut imap, server_thread) =
            start_test_server(&["+ idling\r\n", "a1 OK\r\n", "+ idling\r\n* 4 EXISTS\r\n", "a2 OK\r\n"]);
        let started_at = Instant::now();
        imap.wait_for_change(Duration::from_secs(20), Duration::from_millis(1300))
            .expect("it's there all the time");
        assert!(
            started_at.elapsed() >= Duration::from_millis(1300)
                && started_at.elapsed() < Duration::from_secs(10)
        );
        drop(imap);
        assert_eq!(server_thread.join().expect("heard"), ["a1 IDLE", "DONE", "a2 IDLE", "DONE"]);
    }

    #[test]
    fn what_changes_while_it_ends_counts() {
        let (mut imap, _server_thread) = start_test_server(&["+ idling\r\n", "* 5 EXISTS\r\na1 OK\r\n"]);
        assert!(imap.idle_once(Duration::from_millis(50)).expect("it's there"));
    }

    #[test]
    fn mail_that_comes_during_a_search_isnt_waited_for() {
        let (mut imap, _server_thread) = start_test_server(&["* SEARCH 4\r\n* 5 EXISTS\r\na1 OK\r\n"]);
        assert_eq!(imap.search(&[CommandPart::Plain("ALL")]).expect("found"), [4]);
        let started_at = Instant::now();
        imap.wait_for_change(Duration::from_secs(20), Duration::from_secs(20)).expect("not asked");
        assert!(imap.has_new_mail && started_at.elapsed() < Duration::from_secs(5));
    }

    #[test]
    fn a_mail_is_saved_again_only_if_it_is_missing() {
        let search_commands = ["a1 EXAMINE \"Sent\"", "a2 UID SEARCH HEADER Message-ID {3}", "1@x"];
        let save_commands = ["a3 APPEND \"Sent\" (\\Seen) {4}", "mail"];
        let received_commands = |answers| {
            let (mut imap, server_thread) = start_test_server(answers);
            imap.save_mail_if_missing("Sent", "\\Seen", b"mail", "1@x").expect("saved");
            drop(imap);
            server_thread.join().expect("heard")
        };
        assert_eq!(
            received_commands(&["a1 OK\r\n", "+ go on\r\n", "* SEARCH 4\r\na2 OK\r\n"]),
            search_commands
        );
        let commands_if_missing = received_commands(&[
            "a1 OK\r\n",
            "+ go on\r\n",
            "* SEARCH\r\na2 OK\r\n",
            "+ go on\r\n",
            "a3 OK\r\n",
        ]);
        assert_eq!(commands_if_missing, [&search_commands[..], &save_commands].concat());
        let commands_if_refused =
            received_commands(&["a1 OK\r\n", "+ go on\r\n", "a2 BAD no\r\n", "+ go on\r\n", "a3 OK\r\n"]);
        assert_eq!(commands_if_refused, [&search_commands[..], &save_commands].concat());
    }

    #[test]
    fn a_connection_that_is_gone_is_noticed() {
        let (mut imap, _server_thread) = start_test_server(&["+ idling\r\n"]);
        assert!(matches!(
            imap.wait_for_change(Duration::from_secs(20), Duration::from_millis(50)),
            Err(ConnectionProblem::Lost(_))
        ));
    }

    #[test]
    fn a_folders_name() {
        assert_eq!(decode_folder_name("Skr&AOQ-p"), "Skräp");
        assert_eq!(decode_folder_name("A &- B &2D3cyA-"), "A & B \u{1f4c8}");
        assert_eq!(quote_folder_name(r#"a"b\"#), r#""a\"b\\""#);
    }

    #[test]
    fn fuzz_an_answer() {
        let sample_answer =
            r#"* 3 FETCH (UID 7 FLAGS (\Seen $Label) BODY[HEADER.FIELDS (FROM TO)] "a \"b\"" X NIL) {12}"#;
        let fragments = [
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
        ostrobar_fuzz::fuzz("imap", &[sample_answer, "Skr&AOQ-p"], &fragments, |input| {
            let mut parser = AnswerParser::default();
            parser.parse_line(input);
            drop(parser.finish());
            _ = parse_literal_length(input);
            _ = decode_folder_name(&String::from_utf8_lossy(input));
        });
    }
}
