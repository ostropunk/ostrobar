//! The mail account. It is the first one in aerc's accounts.conf. Its password is only kept in the keyring.

use ostrobar_pill::keyring;
use std::{fs, path::PathBuf, process::Command};

/// The name of the service that the password is saved under in the keyring. The account there is the IMAP
/// user name.
const KEYRING_SERVICE: &str = "ostrobar-mail";
/// How long the user has to unlock the keyring, in seconds.
const UNLOCK_TIME_LIMIT_SECONDS: u32 = 60;
/// The time limit for the account's own password command, in seconds. It is long because the command may ask
/// the user for a passphrase.
const COMMAND_TIME_LIMIT_SECONDS: &str = "120";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Server {
    pub host: String,
    pub port: u16,
    pub user: String,
    /// Whether TLS is used from the start. If not, the connection is switched to TLS with STARTTLS.
    pub starts_with_tls: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Account {
    pub name: String,
    pub imap: Server,
    pub smtp: Server,
    /// The sender, such as "Ada Made-up <ada@example.org>".
    pub from: String,
    password_command: String,
}

pub fn accounts_file() -> PathBuf {
    gio::glib::user_config_dir().join("aerc/accounts.conf")
}

/// Reads the account. Returns `None` if there isn't one.
pub fn read_account() -> Option<Account> {
    parse_account(&fs::read_to_string(accounts_file()).ok()?)
}

fn parse_account(text: &str) -> Option<Account> {
    let mut lines = text.lines().map(str::trim).filter(|line| !line.starts_with(['#', ';']));
    let name = lines.find_map(|line| line.strip_prefix('[')?.strip_suffix(']'))?;
    let account_lines: Vec<_> = lines.take_while(|line| !line.starts_with('[')).collect();
    let setting = |key: &str| {
        account_lines.iter().find_map(|line| {
            let (setting_name, value) = line.split_once('=')?;
            (setting_name.trim() == key).then(|| value.trim().to_owned())
        })
    };
    let imap = parse_server(&setting("source")?, 993, 143)?;
    let smtp = parse_server(&setting("outgoing")?, 465, 587)?;
    let smtp = if smtp.user.is_empty() { Server { user: imap.user.clone(), ..smtp } } else { smtp };
    let from = setting("from").unwrap_or_else(|| imap.user.clone());
    Some(Account {
        name: name.into(),
        from,
        password_command: setting("source-cred-cmd").unwrap_or_default(),
        imap,
        smtp,
    })
}

/// Reads a server address the way aerc writes it, such as "imaps://ada%40example.org@imap.example.org:993".
/// If the scheme ends with an s, TLS is used from the start. `tls_port` and `plain_port` are the ports to use, with
/// and without that, if the address has none.
fn parse_server(address: &str, tls_port: u16, plain_port: u16) -> Option<Server> {
    let (scheme, rest) = address.split_once("://")?;
    let scheme = scheme.split('+').next().unwrap_or_default();
    let starts_with_tls = scheme.ends_with('s');
    let rest = rest.split(['/', '?']).next().unwrap_or_default();
    let (user, host) = rest.rsplit_once('@').unwrap_or(("", rest));
    let user = user.split(':').next().unwrap_or_default();
    let (host, port) = match host.rsplit_once(':') {
        Some((host, port)) => (host, port.parse().ok()?),
        None => (host, if starts_with_tls { tls_port } else { plain_port }),
    };
    (!host.is_empty()).then(|| Server {
        host: host.into(),
        port,
        user: decode_percent_codes(user),
        starts_with_tls,
    })
}

/// Decodes an address, so that "ada%40example.org" becomes "ada@example.org".
fn decode_percent_codes(text: &str) -> String {
    let (mut decoded_bytes, mut rest) = (Vec::new(), text.as_bytes());
    while let Some((first_byte, after)) = rest.split_first() {
        let hex_digits =
            after.get(..2).filter(|digits| *first_byte == b'%' && digits.iter().all(u8::is_ascii_hexdigit));
        let decoded_byte =
            hex_digits.and_then(|digits| u8::from_str_radix(std::str::from_utf8(digits).ok()?, 16).ok());
        decoded_bytes.push(decoded_byte.unwrap_or(*first_byte));
        rest = if decoded_byte.is_some() { &after[2..] } else { after };
    }
    String::from_utf8_lossy(&decoded_bytes).into_owned()
}

#[derive(Debug)]
pub enum UnlockProblem {
    /// The keyring is locked, or the password isn't in it.
    PasswordNotAvailable,
    /// The account's own command failed. The text is the last line of its error message. The user has to do something
    /// about it.
    Failed(String),
    /// The server refused the password, and it isn't sent again until the user asks for it. The text is the server's own.
    LoginRefused(String),
    /// The server didn't let the pill in this time. The password is sent again at `next_try_at`,
    /// as [`crate::login::uptime_ms`] counts.
    LoginDelayed { problem: String, next_try_at: i64 },
    /// The server couldn't be reached. It may work later.
    NoConnection(String),
}

impl Account {
    /// Returns the password. With `prompt`, the user has asked for it: they may be asked to unlock the
    /// keyring, and if the password isn't there, the account's own command is run. Without it, the user isn't
    /// asked anything. It can take a while.
    pub fn read_password(&self, prompt: bool) -> Result<String, UnlockProblem> {
        let user = &self.imap.user;
        let saved_password = (prompt || keyring::is_unlocked())
            .then(|| keyring::read_secret(KEYRING_SERVICE, user, UNLOCK_TIME_LIMIT_SECONDS))
            .flatten();
        if let Some(password) = saved_password {
            return Ok(password);
        }
        if !prompt || self.password_command.is_empty() {
            return Err(UnlockProblem::PasswordNotAvailable);
        }
        let output = Command::new("timeout")
            .args([COMMAND_TIME_LIMIT_SECONDS, "sh", "-c", &self.password_command])
            .output();
        let output = output.map_err(|e| UnlockProblem::Failed(e.to_string()))?;
        let first_line =
            String::from_utf8_lossy(&output.stdout).lines().next().unwrap_or_default().to_owned();
        if output.status.success() && !first_line.is_empty() {
            return Ok(first_line);
        }
        let error_text =
            String::from_utf8_lossy(&output.stderr).trim().lines().last().unwrap_or_default().to_owned();
        Err(UnlockProblem::Failed(error_text))
    }

    #[cfg(test)]
    pub fn made_up_account(from: &str, imap: Server, smtp: Server) -> Self {
        Self { name: String::new(), from: from.into(), password_command: String::new(), imap, smtp }
    }

    /// Returns only the address from the sender, in lower case.
    pub fn address(&self) -> String {
        let people = crate::model::parse_people(&self.from);
        people.first().map_or_else(|| self.imap.user.to_lowercase(), |person| person.address.to_lowercase())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_account_as_aerc_has_it() {
        let text = "# mine\n[Work]\nsource = imaps://ada%40example.org@imap.example.org\noutgoing = smtp://smtp.example.org\n\
                    from = Ada Made-up <Ada@example.org>\nsource-cred-cmd = pass mail\n\n[Other]\nfrom = No <no@example.org>\n";
        let account = parse_account(text).expect("an account");
        let make_server = |host: &str, port, starts_with_tls| Server {
            host: host.into(),
            port,
            user: "ada@example.org".into(),
            starts_with_tls,
        };
        assert_eq!(account.imap, make_server("imap.example.org", 993, true));
        assert_eq!(account.smtp, make_server("smtp.example.org", 587, false));
        assert_eq!((account.name.as_str(), account.password_command.as_str()), ("Work", "pass mail"));
        assert_eq!(account.address(), "ada@example.org");
        assert!(parse_account("source = imaps://x").is_none() && parse_account("[Work]\nfrom = a").is_none());
    }

    #[test]
    fn percent_codes_in_the_user_name() {
        assert_eq!(decode_percent_codes("a%2Bb%zz%4"), "a+b%zz%4");
    }
}
