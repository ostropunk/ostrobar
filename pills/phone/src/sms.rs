//! The phone's SMS, by KDE Connect. They're read from the phone when they're asked for, and nothing of them is kept or logged here.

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
/// How many of a conversation's messages are read, and how many conversations are shown.
const MESSAGES: i32 = 40;
const THREADS: usize = 60;
/// So long the phone has to send the newest of each conversation.
const ANSWERS: Duration = Duration::from_millis(1500);
/// And a conversation; once it says that's all, one may still be on its way.
const LOADS: Duration = Duration::from_secs(6);
const STRAGGLER: Duration = Duration::from_millis(300);
/// So long until the phone tells of one that was sent. (An old KDE Connect doesn't: it's sent all the same.)
const TELLS: Duration = Duration::from_secs(8);
/// What KDE Connect calls one that the user wrote.
const SENT: i64 = 2;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Message {
    pub thread: i64,
    id: i64,
    addresses: Vec<String>,
    /// From the contacts, else the number.
    pub names: Vec<String>,
    pub body: String,
    /// In ms.
    pub date: i64,
    pub sent: bool,
    pub read: bool,
    pub attachments: usize,
}

/// Where one goes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum To {
    Thread(i64),
    Number(String),
}

/// The newest of each conversation, the newest first.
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

/// The last of one, the newest last.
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

/// Sends one, and waits until the phone tells of it, so that what's read next has it.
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
    // (its messages are told of by the device itself, not by a part of it)
    crate::connect::about(phone, "", |its| what(&Object { interface: CONVERSATIONS, ..*its }))
}

/// The message a signal is about.
fn told(signal: &str, what: &Variant, names: &HashMap<String, String>) -> Option<Message> {
    if !["conversationUpdated", "conversationCreated"].contains(&signal) {
        return None;
    }
    message(json(what).get(0)?, names)
}

/// KDE Connect's: [event, text, [[address], …], date, type, read, thread, id, sub id, [attachment, …]].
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

/// A number's last nine digits: +46 70… and 070… are the same.
fn comparable(number: &str) -> String {
    let digits: String = number.chars().filter(char::is_ascii_digit).collect();
    if digits.len() < 7 { digits } else { digits[digits.len().saturating_sub(9)..].to_owned() }
}

/// Names by their numbers, from the contacts KDE Connect keeps here.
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
            // ("TEL;CELL:…")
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
