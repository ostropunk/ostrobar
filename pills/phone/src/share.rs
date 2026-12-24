//! Handles what other pills send to the phone.

use crate::connect::{Ask, files};
use ostrobar_pill::{Event, Geo, RuntimeFolder, gpx, now};
use ostrobar_protocol::message::{Parcel, Receiver};
use std::{fs, path::PathBuf};

pub const RECEIVER: &str = "phone.send";
/// The most characters in a notification on the phone. The rest is cut off.
const LONGEST: usize = 500;

pub fn receiver(label: String) -> Receiver {
    let kinds =
        ["geo", gpx::MIME_TYPE, "text/uri-list", "text/plain", "text/calendar", "notification", "picture"];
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
/// the phone will open is checked first: a place and an event are read and written anew, so that nothing else
/// comes along, and a link must be a web address.
pub fn asks(parcel: &Parcel, shelf: &RuntimeFolder) -> Option<Ask> {
    match parcel.kind.as_str() {
        "notification" => Some(Ask::Ping(parcel.data.chars().take(LONGEST).collect())),
        "text/plain" => Some(Ask::Text(parcel.data.clone())),
        // The phone opens it in its map app.
        "geo" => Geo::read(&parcel.data).map(|place| Ask::Link(place.write_for_apps())),
        gpx::MIME_TYPE => directions(&parcel.data).map(Ask::Link),
        "text/uri-list" => link(&parcel.data).map(|link| Ask::Link(link.into())),
        "picture" => {
            let paths: Vec<_> = parcel.data.lines().map(PathBuf::from).collect();
            let all = !paths.is_empty() && paths.iter().all(|path| path.is_absolute() && path.is_file());
            all.then(|| files(&paths))
        }
        // The event is sent as a file, and the phone's calendar offers to add it.
        "text/calendar" => {
            let (name, event) = calendar_file(&parcel.data)?;
            let file = shelf.save(&name, |path| fs::write(path, event));
            let file = file.inspect_err(|e| eprintln!("the event isn't written: {e}")).ok()?;
            Some(files(&[file]))
        }
        _ => None,
    }
}

/// Returns the name and the content of the file that an event is sent as. The event is written anew, so that
/// only its title, time, place and reminder are sent.
fn calendar_file(data: &str) -> Option<(String, String)> {
    let event = Event::read(data)?;
    let name: String = event.title.chars().filter(|c| c.is_alphanumeric() || *c == ' ').take(40).collect();
    let name = if name.trim().is_empty() { "event" } else { name.trim() };
    Some((format!("{name}.ics"), event.write(now())))
}

/// Returns a link that shows the way in Google Maps, from where a trip starts to where it ends. The phone
/// opens it in the app if it has it, and otherwise in the browser. Google finds its own way between them, and
/// can't be told when to leave. The links are described at
/// <https://developers.google.com/maps/documentation/urls/get-started>.
fn directions(trip: &str) -> Option<String> {
    let (_, legs) = gpx::read(trip)?;
    let (from, to) = (legs.first()?.shape.first()?, legs.last()?.shape.last()?);
    let all = |kind: &str| legs.iter().all(|leg| leg.kind == kind);
    let ways = [("walk", "walking"), ("bike", "bicycling"), ("car", "driving")];
    let mode = ways.into_iter().find(|(kind, _)| all(kind)).map_or("transit", |(_, mode)| mode);
    let point = |(lat, lon): &(f64, f64)| format!("{lat:.6}%2C{lon:.6}");
    let (from, to) = (point(from), point(to));
    Some(format!("https://www.google.com/maps/dir/?api=1&origin={from}&destination={to}&travelmode={mode}"))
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
    fn a_trip_becomes_a_link() {
        let leg = |kind| gpx::Leg {
            line: "",
            kind,
            from: "",
            to: "",
            start: None,
            end: None,
            shape: &[(59.3, 18.1), (59.31, 18.11), (59.32, -0.5)],
        };
        let link = |kinds: &[&'static str]| {
            directions(&gpx::write("", &kinds.iter().map(|kind| leg(kind)).collect::<Vec<_>>()))
        };
        let of = |mode| {
            let ends = "origin=59.300000%2C18.100000&destination=59.320000%2C-0.500000";
            Some(format!("https://www.google.com/maps/dir/?api=1&{ends}&travelmode={mode}"))
        };
        assert_eq!(link(&["bike"]), of("bicycling"));
        assert_eq!(link(&["car"]), of("driving"));
        assert_eq!(link(&["walk", "walk"]), of("walking"));
        assert_eq!(link(&["walk", "METRO"]), of("transit"));
        assert_eq!(directions("<gpx></gpx>"), None);
    }

    #[test]
    fn only_the_event_itself_is_sent() {
        let data = "BEGIN:VEVENT\nUID:a\nDTSTART:20261204T073000Z\nSUMMARY:Dentist\nATTACH:https://a.b/c\n\
            DESCRIPTION:secret\nATTENDEE:mailto:a@b.c\nEND:VEVENT";
        let (name, text) = calendar_file(data).unwrap();
        assert_eq!(name, "Dentist.ics");
        assert!(text.contains("SUMMARY:Dentist") && text.contains("DTSTART:20261204T073000Z"), "{text}");
        assert!(!["ATTACH", "secret", "ATTENDEE"].iter().any(|word| text.contains(word)), "{text}");
    }

    #[test]
    fn only_what_a_phone_may_open() {
        let shelf = RuntimeFolder::new("phone-test");
        let ask = |kind: &str, data: &str| {
            let parcel = Parcel { kind: kind.into(), data: data.into(), label: String::new(), key: None };
            asks(&parcel, &shelf)
        };
        assert_eq!(ask("text/uri-list", "# x\nhttps://a.b/c\r\n"), Some(Ask::Link("https://a.b/c".into())));
        assert_eq!(ask("text/uri-list", "tel:112"), None);
        assert_eq!(ask("text/uri-list", "https://a b"), None);
        let library = Ask::Link("geo:59.3,18.1?q=59.3,18.1(Library)".into());
        assert_eq!(ask("geo", "geo:59.3,18.1?q=Library"), Some(library));
        assert_eq!(ask("geo", "nowhere"), None);
        assert_eq!(ask("picture", "/not/there.png"), None);
        assert_eq!(ask("text/calendar", "not one"), None);
        assert_eq!(ask("notification", &"x".repeat(900)), Some(Ask::Ping("x".repeat(LONGEST))));
    }
}
