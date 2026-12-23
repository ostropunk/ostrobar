//! Handles what other pills send to the phone.

use crate::connect::{Ask, files};
use ostrobar_pill::{Event, Geo, Shelf};
use ostrobar_protocol::message::{Parcel, Receiver};
use std::{fs, path::PathBuf};

pub const RECEIVER: &str = "phone.send";
/// The most characters in a notification on the phone. The rest is cut off.
const LONGEST: usize = 500;

pub fn receiver(label: String) -> Receiver {
    let kinds = ["geo", "text/uri-list", "text/plain", "text/calendar", "notification", "picture"];
    Receiver {
        id: RECEIVER.into(),
        types: kinds.map(Into::into).into(),
        questions: Vec::new(),
        label,
        icon: "phone".into(),
        shows: false,
    }
}

/// Returns what to ask the phone to do with something from another pill, or None if it can't be sent. What
/// the phone will open is checked first: a place is read and written anew, a link must be a web address, and
/// an event must be readable.
pub fn asks(parcel: &Parcel, shelf: &Shelf) -> Option<Ask> {
    match parcel.kind.as_str() {
        "notification" => Some(Ask::Ping(parcel.data.chars().take(LONGEST).collect())),
        "text/plain" => Some(Ask::Text(parcel.data.clone())),
        // The phone opens it in its map app.
        "geo" => Geo::read(&parcel.data).map(|place| Ask::Link(place.write())),
        "text/uri-list" => link(&parcel.data).map(|link| Ask::Link(link.into())),
        "picture" => {
            let paths: Vec<_> = parcel.data.lines().map(PathBuf::from).collect();
            let all = !paths.is_empty() && paths.iter().all(|path| path.is_absolute() && path.is_file());
            all.then(|| files(&paths))
        }
        // The event is sent as a file, and the phone's calendar offers to add it.
        "text/calendar" => {
            let event = Event::read(&parcel.data)?;
            let name: String =
                event.title.chars().filter(|c| c.is_alphanumeric() || *c == ' ').take(40).collect();
            let name = if name.trim().is_empty() { "event" } else { name.trim() };
            let file = shelf.put(&format!("{name}.ics"), |path| fs::write(path, &parcel.data));
            let file = file.inspect_err(|e| eprintln!("the event isn't written: {e}")).ok()?;
            Some(files(&[file]))
        }
        _ => None,
    }
}

/// Returns the first link in the list, if it is a web address.
fn link(list: &str) -> Option<&str> {
    let link = list.lines().map(str::trim).find(|line| !line.is_empty() && !line.starts_with('#'))?;
    let is_web = ["http://", "https://"].iter().any(|start| {
        link.get(..start.len()).is_some_and(|its| its.eq_ignore_ascii_case(start)) && link.len() > start.len()
    });
    (is_web && !link.contains(char::is_whitespace)).then_some(link)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_a_phone_may_open() {
        let shelf = Shelf::new("phone-test");
        let ask = |kind: &str, data: &str| {
            let parcel = Parcel { kind: kind.into(), data: data.into(), label: String::new(), key: None };
            asks(&parcel, &shelf)
        };
        assert_eq!(ask("text/uri-list", "# x\nhttps://a.b/c\r\n"), Some(Ask::Link("https://a.b/c".into())));
        assert_eq!(ask("text/uri-list", "tel:112"), None);
        assert_eq!(ask("text/uri-list", "https://a b"), None);
        assert_eq!(ask("geo", "nowhere"), None);
        assert_eq!(ask("picture", "/not/there.png"), None);
        assert_eq!(ask("text/calendar", "not one"), None);
        assert_eq!(ask("notification", &"x".repeat(900)), Some(Ask::Ping("x".repeat(LONGEST))));
    }
}
