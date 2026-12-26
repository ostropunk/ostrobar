//! Reads and sends the phone's SMS through KDE Connect. The messages are read from the phone when they are
//! needed, and are never saved or logged here.

use gio::glib::{Variant, prelude::*};
use ostrobar_bus::{session::RemoteObject, to_json};
use serde_json::Value as Json;
use std::{
    collections::{BTreeMap, HashMap},
    env, fs,
    path::PathBuf,
    thread,
    time::Duration,
};

const CONVERSATIONS_INTERFACE: &str = "org.kde.kdeconnect.device.conversations";
/// The most messages that are read of a conversation.
const MAX_MESSAGES: i32 = 40;
/// The most conversations that are shown.
const MAX_CONVERSATIONS: usize = 60;
/// How long the phone gets to send the newest message of each conversation.
const NEWEST_MESSAGES_WAIT: Duration = Duration::from_millis(1500);
/// How long the phone gets to send a conversation.
const CONVERSATION_TIME_LIMIT: Duration = Duration::from_secs(6);
/// How long to wait after the phone says that the whole conversation is sent, because a message may still be
/// on its way.
const LATE_MESSAGE_WAIT: Duration = Duration::from_millis(300);
/// How long to wait for the phone to report a message that was sent. An old KDE Connect never reports it, but
/// the message is sent anyway.
const SENT_REPORT_TIME_LIMIT: Duration = Duration::from_secs(8);
/// KDE Connect's number for a message that the user wrote.
const SENT_TYPE: i64 = 2;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Message {
    pub conversation_id: i64,
    id: i64,
    addresses: Vec<String>,
    /// The names from the phone's contacts, or the numbers of those who aren't there.
    pub names: Vec<String>,
    pub body: String,
    /// Milliseconds since 1970.
    pub date: i64,
    pub is_from_user: bool,
    pub is_read: bool,
    pub attachment_count: usize,
}

/// Who a message is sent to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Recipient {
    Conversation(i64),
    Number(String),
}

/// Returns the newest message of each conversation, with the newest first.
pub fn read_conversations(phone_id: &str) -> Result<Vec<Message>, String> {
    let names = read_contact_names(phone_id);
    with_conversations(phone_id, |object| {
        object.call("requestAllConversationThreads", None)?;
        thread::sleep(NEWEST_MESSAGES_WAIT);
        let answer = to_json(&object.call("activeConversations", None)?);
        let items = answer.get(0).and_then(Json::as_array).into_iter().flatten();
        let mut messages: Vec<_> = items.filter_map(|item| read_message(item, &names)).collect();
        messages.sort_by_key(|message| std::cmp::Reverse(message.date));
        messages.truncate(MAX_CONVERSATIONS);
        Ok(messages)
    })
}

/// Returns the last messages of a conversation, with the newest last.
pub fn read_conversation(phone_id: &str, conversation_id: i64) -> Result<Vec<Message>, String> {
    let names = read_contact_names(phone_id);
    let mut messages = BTreeMap::new();
    let on_signal = |signal: &str, content: &Variant| {
        if signal == "conversationLoaded" {
            return (content.try_child_get::<i64>(0) == Ok(Some(conversation_id)))
                .then_some(LATE_MESSAGE_WAIT);
        }
        if let Some(message) = message_from_signal(signal, content, &names)
            .filter(|message| message.conversation_id == conversation_id)
        {
            messages.insert((message.date, message.id), message);
        }
        None
    };
    let arguments = (conversation_id, 0, MAX_MESSAGES).to_variant();
    with_conversations(phone_id, |object| {
        object.call_and_listen("requestConversation", Some(&arguments), CONVERSATION_TIME_LIMIT, on_signal)
    })?;
    let skipped_count = messages.len().saturating_sub(MAX_MESSAGES as usize);
    Ok(messages.into_values().skip(skipped_count).collect())
}

/// Sends a message, and waits until the phone reports it. The message is then included the next time the
/// conversation is read.
pub fn send_message(phone_id: &str, recipient: &Recipient, text: &str) -> Result<(), String> {
    let files = Vec::<Variant>::new();
    let (method, arguments) = match recipient {
        Recipient::Conversation(conversation_id) => {
            ("replyToConversation", (*conversation_id, text, files).to_variant())
        }
        Recipient::Number(number) => {
            let number: String = number.chars().filter(|c| c.is_ascii_digit() || *c == '+').collect();
            if number.is_empty() {
                return Err("no number".into());
            }
            ("sendWithoutConversation", (vec![(number,).to_variant()], text, files).to_variant())
        }
    };
    let no_names = HashMap::new();
    let on_signal = |signal: &str, content: &Variant| {
        let is_ours = message_from_signal(signal, content, &no_names)
            .filter(|message| message.is_from_user)
            .is_some_and(|message| match recipient {
                Recipient::Conversation(conversation_id) => message.conversation_id == *conversation_id,
                Recipient::Number(number) => message
                    .addresses
                    .iter()
                    .any(|address| comparable_number(address) == comparable_number(number)),
            });
        is_ours.then_some(Duration::ZERO)
    };
    with_conversations(phone_id, |conversations| {
        conversations.call_and_listen(method, Some(&arguments), SENT_REPORT_TIME_LIMIT, on_signal)
    })
    .map(|_| ())
}

fn with_conversations<T>(phone_id: &str, action: impl FnOnce(&RemoteObject) -> T) -> T {
    // The signals about messages come from the device's own object, not from a plugin's.
    crate::kde_connect::with_object(phone_id, "", |object| {
        action(&RemoteObject { interface: CONVERSATIONS_INTERFACE, ..*object })
    })
}

/// Reads the message from a signal, if the signal is about one.
fn message_from_signal(signal: &str, content: &Variant, names: &HashMap<String, String>) -> Option<Message> {
    if !["conversationUpdated", "conversationCreated"].contains(&signal) {
        return None;
    }
    read_message(to_json(content).get(0)?, names)
}

/// Reads a message as KDE Connect writes it: `[event, text, [[address], …], date, type, read, thread, id, sub id,
/// [attachment, …]]`.
fn read_message(json: &Json, names: &HashMap<String, String>) -> Option<Message> {
    let number_at = |index: usize| json.get(index)?.as_i64();
    let addresses =
        json.get(2)?.as_array()?.iter().filter_map(|address| address.get(0)?.as_str().map(str::to_owned));
    let addresses: Vec<_> = addresses.collect();
    let name_of = |address: &String| names.get(&comparable_number(address)).unwrap_or(address).clone();
    Some(Message {
        conversation_id: number_at(6)?,
        id: number_at(7)?,
        names: addresses.iter().map(name_of).collect(),
        addresses,
        body: json.get(1)?.as_str()?.to_owned(),
        date: number_at(3)?,
        is_from_user: number_at(4)? == SENT_TYPE,
        is_read: number_at(5)? != 0,
        attachment_count: json.get(9).and_then(Json::as_array).map_or(0, Vec::len),
    })
}

/// Returns the last nine digits of a number, so that +46 70… and 070… count as the same.
fn comparable_number(number: &str) -> String {
    let digits: String = number.chars().filter(char::is_ascii_digit).collect();
    if digits.len() < 7 { digits } else { digits[digits.len().saturating_sub(9)..].to_owned() }
}

/// Returns names by their numbers, from the contacts that KDE Connect keeps on this computer.
fn read_contact_names(phone_id: &str) -> HashMap<String, String> {
    let data_folder = env::var_os("XDG_DATA_HOME").map(PathBuf::from).filter(|path| path.is_absolute());
    let data_folder = data_folder.or_else(|| Some(PathBuf::from(env::var_os("HOME")?).join(".local/share")));
    let folder = data_folder.unwrap_or_default().join("kpeoplevcard").join(format!("kdeconnect-{phone_id}"));
    let card_files = fs::read_dir(folder).into_iter().flatten().flatten().map(|file| file.path());
    let card_files = card_files.filter(|path| path.extension().is_some_and(|extension| extension == "vcf"));
    card_files
        .filter_map(|path| fs::read(path).ok())
        .flat_map(|card| numbers_and_names(&String::from_utf8_lossy(&card)))
        .collect()
}

fn numbers_and_names(card: &str) -> Vec<(String, String)> {
    let values = |wanted_property: &'static str| {
        card.lines().filter_map(move |line| {
            let (property, value) = line.split_once(':')?;
            // A line can have parameters after the name, as in "TEL;CELL:…".
            (property.split(';').next() == Some(wanted_property)).then(|| value.trim().to_owned())
        })
    };
    let Some(name) = values("FN").next() else { return Vec::new() };
    values("TEL").map(|number| (comparable_number(&number), name.clone())).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_message_with_its_names() {
        let card = "BEGIN:VCARD\nFN:Ada L\nTEL;CELL:+46 70 123 45 67\nTEL:08-123\nEND:VCARD";
        let names_by_number: HashMap<_, _> = numbers_and_names(card).into_iter().collect();
        let json =
            json!([1, "Hi", [["0701234567"], ["112"]], 5000, 2, 1, 7, 3, 0, [[1, "image/png", "", "x"]]]);
        let message = read_message(&json, &names_by_number).unwrap();
        assert_eq!(
            (message.names, message.is_from_user, message.is_read, message.attachment_count),
            (vec!["Ada L".into(), "112".into()], true, true, 1)
        );
        assert_eq!((message.conversation_id, message.id, message.date), (7, 3, 5000));
        assert!(read_message(&json!(["short"]), &names_by_number).is_none());
    }
}
