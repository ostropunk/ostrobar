//! The account: the first one in aerc's accounts.conf, and its password, which is in the keyring only.

use ostrobar_pill::keyring;
use std::{fs, path::PathBuf, process::Command};

/// In the keyring, with the IMAP user's name as the account.
const SERVICE: &str = "ostrobar-mail";
/// So long the user has to unlock it, in seconds.
const PATIENCE: u32 = 60;
/// The account's own command may ask for a passphrase.
const COMMANDS_PATIENCE: &str = "120";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Server {
    pub host: String,
    pub port: u16,
    pub user: String,
    /// TLS from the start, or the connection is turned into that (STARTTLS).
    pub tls: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Account {
    pub name: String,
    pub imap: Server,
    pub smtp: Server,
    /// "Ada Made-up <ada@example.org>"
    pub from: String,
    command: String,
}

pub fn file() -> PathBuf {
    gio::glib::user_config_dir().join("aerc/accounts.conf")
}

/// None: there's no account.
pub fn read() -> Option<Account> {
    parse(&fs::read_to_string(file()).ok()?)
}

fn parse(text: &str) -> Option<Account> {
    let mut lines = text.lines().map(str::trim).filter(|line| !line.starts_with(['#', ';']));
    let name = lines.find_map(|line| line.strip_prefix('[')?.strip_suffix(']'))?;
    let own: Vec<_> = lines.take_while(|line| !line.starts_with('[')).collect();
    let get = |key: &str| {
        own.iter().find_map(|line| {
            let (its, value) = line.split_once('=')?;
            (its.trim() == key).then(|| value.trim().to_owned())
        })
    };
    let imap = server(&get("source")?, 993, 143)?;
    let smtp = server(&get("outgoing")?, 465, 587)?;
    let smtp = if smtp.user.is_empty() { Server { user: imap.user.clone(), ..smtp } } else { smtp };
    let from = get("from").unwrap_or_else(|| imap.user.clone());
    Some(Account { name: name.into(), from, command: get("source-cred-cmd").unwrap_or_default(), imap, smtp })
}

/// "imaps://ada%40example.org@imap.example.org:993", as aerc has them: with an s it's TLS from the start.
fn server(address: &str, secure: u16, plain: u16) -> Option<Server> {
    let (scheme, rest) = address.split_once("://")?;
    let scheme = scheme.split('+').next().unwrap_or_default();
    let tls = scheme.ends_with('s');
    let rest = rest.split(['/', '?']).next().unwrap_or_default();
    let (user, host) = rest.rsplit_once('@').unwrap_or(("", rest));
    let user = user.split(':').next().unwrap_or_default();
    let (host, port) = match host.rsplit_once(':') {
        Some((host, port)) => (host, port.parse().ok()?),
        None => (host, if tls { secure } else { plain }),
    };
    (!host.is_empty()).then(|| Server { host: host.into(), port, user: decoded(user), tls })
}

/// "ada%40example.org" → "ada@example.org"
fn decoded(text: &str) -> String {
    let (mut all, mut rest) = (Vec::new(), text.as_bytes());
    while let Some((one, after)) = rest.split_first() {
        let code = after.get(..2).filter(|two| *one == b'%' && two.iter().all(u8::is_ascii_hexdigit));
        let code = code.and_then(|two| u8::from_str_radix(std::str::from_utf8(two).ok()?, 16).ok());
        all.push(code.unwrap_or(*one));
        rest = if code.is_some() { &after[2..] } else { after };
    }
    String::from_utf8_lossy(&all).into_owned()
}

#[derive(Debug)]
pub enum Locked {
    /// It's in a keyring that's locked, or there's none of it.
    Waiting,
    /// The account's own command, in its words.
    Failed(String),
}

impl Account {
    /// `prompt`: the user wants it: they may be asked to unlock the keyring, and then the account's own command is run.
    /// Without, nobody is asked anything. It takes a while.
    pub fn password(&self, prompt: bool) -> Result<String, Locked> {
        let user = &self.imap.user;
        let kept = (prompt || keyring::is_open()).then(|| keyring::read(SERVICE, user, PATIENCE)).flatten();
        if let Some(password) = kept {
            return Ok(password);
        }
        if !prompt || self.command.is_empty() {
            return Err(Locked::Waiting);
        }
        let done = Command::new("timeout").args([COMMANDS_PATIENCE, "sh", "-c", &self.command]).output();
        let done = done.map_err(|e| Locked::Failed(e.to_string()))?;
        let first = String::from_utf8_lossy(&done.stdout).lines().next().unwrap_or_default().to_owned();
        if done.status.success() && !first.is_empty() {
            return Ok(first);
        }
        let said = String::from_utf8_lossy(&done.stderr).trim().lines().last().unwrap_or_default().to_owned();
        Err(Locked::Failed(said))
    }

    #[cfg(test)]
    pub fn made_up(from: &str, imap: Server, smtp: Server) -> Self {
        Self { name: String::new(), from: from.into(), command: String::new(), imap, smtp }
    }

    /// Its address alone, in small letters.
    pub fn address(&self) -> String {
        let people = crate::model::people(&self.from);
        people.first().map_or_else(|| self.imap.user.to_lowercase(), |one| one.addr.to_lowercase())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_account_as_aerc_has_it() {
        let text = "# mine\n[Work]\nsource = imaps://ada%40example.org@imap.example.org\noutgoing = smtp://smtp.example.org\n\
                    from = Ada Made-up <Ada@example.org>\nsource-cred-cmd = pass mail\n\n[Other]\nfrom = No <no@example.org>\n";
        let account = parse(text).expect("an account");
        let server =
            |host: &str, port, tls| Server { host: host.into(), port, user: "ada@example.org".into(), tls };
        assert_eq!(account.imap, server("imap.example.org", 993, true));
        assert_eq!(account.smtp, server("smtp.example.org", 587, false));
        assert_eq!((account.name.as_str(), account.command.as_str()), ("Work", "pass mail"));
        assert_eq!(account.address(), "ada@example.org");
        assert!(parse("source = imaps://x").is_none() && parse("[Work]\nfrom = a").is_none());
    }

    #[test]
    fn a_name_with_signs_in_it() {
        assert_eq!(decoded("a%2Bb%zz%4"), "a+b%zz%4");
    }
}
