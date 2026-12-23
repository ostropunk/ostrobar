//! The mail account. It is the first one in aerc's accounts.conf. Its password is only kept in the keyring.

use ostrobar_pill::keyring;
use std::{fs, path::PathBuf, process::Command};

/// The name of the service that the password is saved under in the keyring. The account there is the IMAP
/// user name.
const SERVICE: &str = "ostrobar-mail";
/// How long the user has to unlock the keyring, in seconds.
const PATIENCE: u32 = 60;
/// The time limit for the account's own password command, in seconds. It is long because the command may ask
/// the user for a passphrase.
const COMMANDS_PATIENCE: &str = "120";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Server {
    pub host: String,
    pub port: u16,
    pub user: String,
    /// Whether TLS is used from the start. If not, the connection is switched to TLS with STARTTLS.
    pub tls: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Account {
    pub name: String,
    pub imap: Server,
    pub smtp: Server,
    /// The sender, such as "Ada Made-up <ada@example.org>".
    pub from: String,
    command: String,
}

pub fn file() -> PathBuf {
    gio::glib::user_config_dir().join("aerc/accounts.conf")
}

/// Reads the account. Returns `None` if there isn't one.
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

/// Reads a server address the way aerc writes it, such as "imaps://ada%40example.org@imap.example.org:993".
/// If the scheme ends with an s, TLS is used from the start. `secure` and `plain` are the ports to use, with
/// and without that, if the address has none.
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

/// Decodes an address, so that "ada%40example.org" becomes "ada@example.org".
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
    /// The keyring is locked, or the password isn't in it.
    Waiting,
    /// The account's own command failed. The text is the last line of its error message.
    Failed(String),
}

impl Account {
    /// Returns the password. With `prompt`, the user has asked for it: they may be asked to unlock the
    /// keyring, and if the password isn't there, the account's own command is run. Without it, the user isn't
    /// asked anything. It can take a while.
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

    /// Returns only the address from the sender, in lower case.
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
