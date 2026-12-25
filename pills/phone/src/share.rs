//! Handles what other pills send to the phone.

use crate::kde_connect::{PhoneRequest, files_request};
use ostrobar_pill::{CalendarEvent, GeoUri, TemporaryFolder, gpx, now};
use ostrobar_protocol::message::{Parcel, Receiver};
use std::{fs, path::PathBuf};

pub const RECEIVER_ID: &str = "phone.send";
/// The most characters in a notification on the phone. The rest is cut off.
const MAX_NOTIFICATION_CHARS: usize = 500;

pub fn receiver(label: String) -> Receiver {
    let content_types =
        ["geo", gpx::MIME_TYPE, "text/uri-list", "text/plain", "text/calendar", "notification", "picture"];
    Receiver {
        id: RECEIVER_ID.into(),
        types: content_types.map(Into::into).into(),
        questions: Vec::new(),
        label,
        icon: "phone".into(),
        shows: false,
    }
}

/// Returns what to ask the phone to do with something from another pill, or None if it can't be sent. What
/// the phone will open is checked first: a place and an event are read and written anew, so that nothing else
/// comes along, and a link must be a web address.
pub fn phone_request(parcel: &Parcel, runtime_folder: &TemporaryFolder) -> Option<PhoneRequest> {
    match parcel.kind.as_str() {
        "notification" => {
            Some(PhoneRequest::Notification(parcel.data.chars().take(MAX_NOTIFICATION_CHARS).collect()))
        }
        "text/plain" => Some(PhoneRequest::Text(parcel.data.clone())),
        // The phone opens it in its map app.
        "geo" => GeoUri::parse(&parcel.data).map(|place| PhoneRequest::Link(place.to_uri_for_apps())),
        gpx::MIME_TYPE => directions(&parcel.data).map(PhoneRequest::Link),
        "text/uri-list" => first_web_link(&parcel.data).map(|link| PhoneRequest::Link(link.into())),
        "picture" => {
            let paths: Vec<_> = parcel.data.lines().map(PathBuf::from).collect();
            let are_files =
                !paths.is_empty() && paths.iter().all(|path| path.is_absolute() && path.is_file());
            are_files.then(|| files_request(&paths))
        }
        // The event is sent as a file, and the phone's calendar offers to add it.
        "text/calendar" => {
            let (name, event) = calendar_file(&parcel.data)?;
            let file = runtime_folder.save(&name, |path| fs::write(path, event));
            let file = file.inspect_err(|e| eprintln!("the event isn't written: {e}")).ok()?;
            Some(files_request(&[file]))
        }
        _ => None,
    }
}

/// Returns the name and the content of the file that an event is sent as. The event is written anew, so that
/// only its title, time, place and reminder are sent.
fn calendar_file(data: &str) -> Option<(String, String)> {
    let event = CalendarEvent::from_ical(data)?;
    let name: String = event.title.chars().filter(|c| c.is_alphanumeric() || *c == ' ').take(40).collect();
    let name = if name.trim().is_empty() { "event" } else { name.trim() };
    Some((format!("{name}.ics"), event.to_ical(now())))
}

/// Returns a link that shows the way in Google Maps, from where a trip starts to where it ends. The phone
/// opens it in the app if it has it, and otherwise in the browser. Google finds its own way between them, and
/// can't be told when to leave. The links are described at
/// <https://developers.google.com/maps/documentation/urls/get-started>.
fn directions(trip: &str) -> Option<String> {
    let (_, legs) = gpx::read_trip(trip)?;
    let (from, to) = (legs.first()?.points.first()?, legs.last()?.points.last()?);
    let is_every_leg = |kind: &str| legs.iter().all(|leg| leg.kind == kind);
    let travel_modes = [("walk", "walking"), ("bike", "bicycling"), ("car", "driving")];
    let mode =
        travel_modes.into_iter().find(|(kind, _)| is_every_leg(kind)).map_or("transit", |(_, mode)| mode);
    let format_point = |(lat, lon): &(f64, f64)| format!("{lat:.6}%2C{lon:.6}");
    let (from, to) = (format_point(from), format_point(to));
    Some(format!("https://www.google.com/maps/dir/?api=1&origin={from}&destination={to}&travelmode={mode}"))
}

/// Returns the first link in the list, if it is a web address.
fn first_web_link(list: &str) -> Option<&str> {
    let link = list.lines().map(str::trim).find(|line| !line.is_empty() && !line.starts_with('#'))?;
    let is_web = ["http://", "https://"].iter().any(|scheme| {
        link.get(..scheme.len()).is_some_and(|beginning| beginning.eq_ignore_ascii_case(scheme))
            && link.len() > scheme.len()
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
            points: &[(59.3, 18.1), (59.31, 18.11), (59.32, -0.5)],
        };
        let link_for = |kinds: &[&'static str]| {
            directions(&gpx::to_xml("", &kinds.iter().map(|kind| leg(kind)).collect::<Vec<_>>()))
        };
        let expected_link = |mode| {
            let ends = "origin=59.300000%2C18.100000&destination=59.320000%2C-0.500000";
            Some(format!("https://www.google.com/maps/dir/?api=1&{ends}&travelmode={mode}"))
        };
        assert_eq!(link_for(&["bike"]), expected_link("bicycling"));
        assert_eq!(link_for(&["car"]), expected_link("driving"));
        assert_eq!(link_for(&["walk", "walk"]), expected_link("walking"));
        assert_eq!(link_for(&["walk", "METRO"]), expected_link("transit"));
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
        let runtime_folder = TemporaryFolder::new("phone-test");
        let request_for = |kind: &str, data: &str| {
            let parcel = Parcel { kind: kind.into(), data: data.into(), label: String::new(), key: None };
            phone_request(&parcel, &runtime_folder)
        };
        assert_eq!(
            request_for("text/uri-list", "# x\nhttps://a.b/c\r\n"),
            Some(PhoneRequest::Link("https://a.b/c".into()))
        );
        assert_eq!(request_for("text/uri-list", "tel:112"), None);
        assert_eq!(request_for("text/uri-list", "https://a b"), None);
        let library = PhoneRequest::Link("geo:59.3,18.1?q=59.3,18.1(Library)".into());
        assert_eq!(request_for("geo", "geo:59.3,18.1?q=Library"), Some(library));
        assert_eq!(request_for("geo", "nowhere"), None);
        assert_eq!(request_for("picture", "/not/there.png"), None);
        assert_eq!(request_for("text/calendar", "not one"), None);
        assert_eq!(
            request_for("notification", &"x".repeat(900)),
            Some(PhoneRequest::Notification("x".repeat(MAX_NOTIFICATION_CHARS)))
        );
    }
}
