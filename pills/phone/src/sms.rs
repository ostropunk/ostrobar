//! Reads and sends the phone's SMS through KDE Connect. The messages are read from the phone when they are
//! needed, and are never saved or logged here.

use gio::glib::{Variant, prelude::*};
use ostrobar_bus::{json, session::Object};
use serde_json::Value as Json;
use std::{
    collections::{BTreeMap, HashMap},
    env, fs,
    path::PathBuf,
    thread,
    time::Duration,
};

const CONVERSATIONS: &str = "org.kde.kdeconnect.device.conversations";
/// The most messages that are read of a conversation.
const MESSAGES: i32 = 40;
/// The most conversations that are shown.
const THREADS: usize = 60;
/// How long the phone gets to send the newest message of each conversation.
const ANSWERS: Duration = Duration::from_millis(1500);
/// How long the phone gets to send a conversation.
const LOADS: Duration = Duration::from_secs(6);
/// How long to wait after the phone says that the whole conversation is sent, because a message may still be
/// on its way.
const STRAGGLER: Duration = Duration::from_millis(300);
/// How long to wait for the phone to report a message that was sent. An old KDE Connect never reports it, but
/// the message is sent anyway.
const TELLS: Duration = Duration::from_secs(8);
/// KDE Connect's number for a message that the user wrote.
const SENT: i64 = 2;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Message {
    pub thread: i64,
    id: i64,
    addresses: Vec<String>,
    /// The names from the phone's contacts, or the numbers of those who aren't there.
    pub names: Vec<String>,
    pub body: String,
    /// Milliseconds since 1970.
    pub date: i64,
    pub sent: bool,
    pub read: bool,
    pub attachments: usize,
}

/// Who a message is sent to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum To {
    Thread(i64),
    Number(String),
}

/// Returns the newest message of each conversation, with the newest first.
pub fn threads(phone: &str) -> Result<Vec<Message>, String> {
    let names = contacts(phone);
    with(phone, |its| {
        its.call("requestAllConversationThreads", None)?;
        thread::sleep(ANSWERS);
        let answer = json(&its.call("activeConversations", None)?);
        let all = answer.get(0).and_then(Json::as_array).into_iter().flatten();
        let mut all: Vec<_> = all.filter_map(|one| message(one, &names)).collect();
        all.sort_by_key(|one| std::cmp::Reverse(one.date));
        all.truncate(THREADS);
        Ok(all)
    })
}

/// Returns the last messages of a conversation, with the newest last.
pub fn conversation(phone: &str, thread: i64) -> Result<Vec<Message>, String> {
    let names = contacts(phone);
    let mut all = BTreeMap::new();
    let hear = |name: &str, what: &Variant| {
        if name == "conversationLoaded" {
            return (what.try_child_get::<i64>(0) == Ok(Some(thread))).then_some(STRAGGLER);
        }
        if let Some(one) = told(name, what, &names).filter(|one| one.thread == thread) {
            all.insert((one.date, one.id), one);
        }
        None
    };
    let about = (thread, 0, MESSAGES).to_variant();
    with(phone, |its| its.call_and_hear("requestConversation", Some(&about), LOADS, hear))?;
    let first = all.len().saturating_sub(MESSAGES as usize);
    Ok(all.into_values().skip(first).collect())
}

/// Sends a message, and waits until the phone reports it. The message is then included the next time the
/// conversation is read.
pub fn send(phone: &str, to: &To, text: &str) -> Result<(), String> {
    let files = Vec::<Variant>::new();
    let (method, about) = match to {
        To::Thread(thread) => ("replyToConversation", (*thread, text, files).to_variant()),
        To::Number(number) => {
            let number: String = number.chars().filter(|c| c.is_ascii_digit() || *c == '+').collect();
            if number.is_empty() {
                return Err("no number".into());
            }
            ("sendWithoutConversation", (vec![(number,).to_variant()], text, files).to_variant())
        }
    };
    let none = HashMap::new();
    let hear = |name: &str, what: &Variant| {
        let ours = told(name, what, &none).filter(|one| one.sent).is_some_and(|one| match to {
            To::Thread(thread) => one.thread == *thread,
            To::Number(number) => one.addresses.iter().any(|its| comparable(its) == comparable(number)),
        });
        ours.then_some(Duration::ZERO)
    };
    with(phone, |its| its.call_and_hear(method, Some(&about), TELLS, hear)).map(|_| ())
}

fn with<T>(phone: &str, what: impl FnOnce(&Object) -> T) -> T {
    // The signals about messages come from the device's own object, not from a plugin's.
    crate::connect::about(phone, "", |its| what(&Object { interface: CONVERSATIONS, ..*its }))
}

/// Reads the message from a signal, if the signal is about one.
fn told(signal: &str, what: &Variant, names: &HashMap<String, String>) -> Option<Message> {
    if !["conversationUpdated", "conversationCreated"].contains(&signal) {
        return None;
    }
    message(json(what).get(0)?, names)
}

/// Reads a message as KDE Connect writes it: `[event, text, [[address], …], date, type, read, thread, id, sub id,
/// [attachment, …]]`.
fn message(one: &Json, names: &HashMap<String, String>) -> Option<Message> {
    let number = |at: usize| one.get(at)?.as_i64();
    let addresses = one.get(2)?.as_array()?.iter().filter_map(|one| one.get(0)?.as_str().map(str::to_owned));
    let addresses: Vec<_> = addresses.collect();
    let name = |address: &String| names.get(&comparable(address)).unwrap_or(address).clone();
    Some(Message {
        thread: number(6)?,
        id: number(7)?,
        names: addresses.iter().map(name).collect(),
        addresses,
        body: one.get(1)?.as_str()?.to_owned(),
        date: number(3)?,
        sent: number(4)? == SENT,
        read: number(5)? != 0,
        attachments: one.get(9).and_then(Json::as_array).map_or(0, Vec::len),
    })
}

/// Returns the last nine digits of a number, so that +46 70… and 070… count as the same.
fn comparable(number: &str) -> String {
    let digits: String = number.chars().filter(char::is_ascii_digit).collect();
    if digits.len() < 7 { digits } else { digits[digits.len().saturating_sub(9)..].to_owned() }
}

/// Returns names by their numbers, from the contacts that KDE Connect keeps on this computer.
fn contacts(phone: &str) -> HashMap<String, String> {
    let data = env::var_os("XDG_DATA_HOME").map(PathBuf::from).filter(|data| data.is_absolute());
    let data = data.or_else(|| Some(PathBuf::from(env::var_os("HOME")?).join(".local/share")));
    let folder = data.unwrap_or_default().join("kpeoplevcard").join(format!("kdeconnect-{phone}"));
    let cards = fs::read_dir(folder).into_iter().flatten().flatten().map(|file| file.path());
    let cards = cards.filter(|path| path.extension().is_some_and(|kind| kind == "vcf"));
    cards
        .filter_map(|path| fs::read(path).ok())
        .flat_map(|card| names(&String::from_utf8_lossy(&card)))
        .collect()
}

fn names(card: &str) -> Vec<(String, String)> {
    let values = |wanted: &'static str| {
        card.lines().filter_map(move |line| {
            let (what, value) = line.split_once(':')?;
            // A line can have parameters after the name, as in "TEL;CELL:…".
            (what.split(';').next() == Some(wanted)).then(|| value.trim().to_owned())
        })
    };
    let Some(name) = values("FN").next() else { return Vec::new() };
    values("TEL").map(|number| (comparable(&number), name.clone())).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_message_with_its_names() {
        let card = "BEGIN:VCARD\nFN:Ada L\nTEL;CELL:+46 70 123 45 67\nTEL:08-123\nEND:VCARD";
        let names: HashMap<_, _> = names(card).into_iter().collect();
        let one =
            json!([1, "Hi", [["0701234567"], ["112"]], 5000, 2, 1, 7, 3, 0, [[1, "image/png", "", "x"]]]);
        let one = message(&one, &names).unwrap();
        assert_eq!(
            (one.names, one.sent, one.read, one.attachments),
            (vec!["Ada L".into(), "112".into()], true, true, 1)
        );
        assert_eq!((one.thread, one.id, one.date), (7, 3, 5000));
        assert!(message(&json!(["short"]), &names).is_none());
    }
}
