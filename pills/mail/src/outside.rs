//! Beyond the pill: what other pills send to be mailed, and the mail client used while there's no envelope on the bar.

use crate::letters::Draft;
use ostrobar_pill::{
    Clock, Event, Geo, TerminalWindow,
    compositor::{self, Command},
    launch, launch_in_terminal,
    web::escaped,
};
use ostrobar_protocol::message::Parcel;

pub const TAKES: [&str; 4] = ["geo", "text/plain", "text/uri-list", "text/calendar"];
/// aerc's window, for the user's window rules too.
const CLASS: &str = "ostrobar-mail";
/// More of a text isn't taken, in characters.
const MOST: usize = 100_000;

/// A new mail with it as its text.
pub fn draft(parcel: &Parcel, clock: &Clock) -> Option<Draft> {
    let label = parcel.label.clone();
    let (title, body) = match parcel.kind.as_str() {
        "geo" => {
            let place = Geo::read(&parcel.data)?;
            let at = format!("{:.5}/{:.5}", place.lat, place.lon);
            let (lat, lon) = (place.lat, place.lon);
            let link = format!("https://www.openstreetmap.org/?mlat={lat:.5}&mlon={lon:.5}#map=17/{at}");
            let title = if place.name.is_empty() { label } else { place.name.clone() };
            (
                title,
                [place.name, link].into_iter().filter(|one| !one.is_empty()).collect::<Vec<_>>().join("\n"),
            )
        }
        "text/calendar" => {
            let event = Event::read(&parcel.data)?;
            let (day, end) = (clock.date(event.start), clock.date(event.end));
            let when = match () {
                () if event.all_day => day,
                () if event.end <= event.start => format!("{day} {}", clock.time(event.start)),
                () if day == end => format!("{day} {}–{}", clock.time(event.start), clock.time(event.end)),
                () => format!("{day} {} – {end} {}", clock.time(event.start), clock.time(event.end)),
            };
            let title = if event.title.is_empty() { label } else { event.title.clone() };
            let lines = [event.title, when, event.location];
            (title, lines.into_iter().filter(|one| !one.is_empty()).collect::<Vec<_>>().join("\n"))
        }
        _ => (label, parcel.data.chars().take(MOST).collect()),
    };
    let (subject, body) = (title.split_whitespace().collect::<Vec<_>>().join(" "), body);
    (!body.trim().is_empty()).then(|| Draft { subject, body, ..Draft::default() })
}

/// "mailto:ada@example.org?subject=Lunch"
pub fn mailto(draft: &Draft) -> String {
    let asks = [("subject", &draft.subject), ("body", &draft.body)];
    let asks = asks
        .iter()
        .filter(|(_, text)| !text.is_empty())
        .map(|(name, text)| format!("{name}={}", escaped(text)));
    let asks = asks.collect::<Vec<_>>().join("&");
    let to = if draft.to.contains('@') { draft.to.trim() } else { "" };
    format!("mailto:{to}{}{asks}", if asks.is_empty() { "" } else { "?" })
}

/// The user's mail client, with a link or only its window: the one that's open comes forward.
pub fn open(client: &str, link: &str) {
    if link.is_empty() && comes_forward(client) {
        return;
    }
    if client == "aerc" {
        let program: Vec<_> = ["aerc", link].into_iter().filter(|part| !part.is_empty()).collect();
        return launch_in_terminal(
            &program,
            &TerminalWindow { class: CLASS, title: "aerc", ..TerminalWindow::default() },
        );
    }
    let program: Vec<_> = client.split_whitespace().chain([link]).filter(|part| !part.is_empty()).collect();
    launch(&program);
}

fn comes_forward(client: &str) -> bool {
    let program = client.split_whitespace().next().unwrap_or_default().rsplit('/').next().unwrap_or_default();
    let apps: &[&str] = match program {
        "aerc" => &[CLASS],
        "thunderbird" => &["thunderbird", "org.mozilla.thunderbird", "net.thunderbird.thunderbird"],
        other => &[other],
    };
    let Some(compositor) = compositor::current() else { return false };
    let state = compositor.state().unwrap_or_default();
    let window = state.windows.iter().find(|one| apps.iter().any(|app| one.app.eq_ignore_ascii_case(app)));
    window.is_some_and(|window| compositor.send(Command::FocusWindow(&window.id)).is_ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parcel(kind: &str, data: &str) -> Parcel {
        Parcel { kind: kind.into(), data: data.into(), label: "A label".into(), key: None }
    }

    #[test]
    fn what_others_send() {
        let clock = Clock::new(&Default::default(), &Default::default());
        let place = draft(&parcel("geo", "geo:59.5,18.25?q=Caf%C3%A9"), &clock).expect("a draft");
        assert_eq!(place.subject, "Café");
        assert!(place.body.starts_with("Café\nhttps://www.openstreetmap.org/?mlat=59.50000&mlon=18.25000"));
        let text = draft(&parcel("text/plain", "Hi"), &clock).expect("a draft");
        assert_eq!((text.subject.as_str(), text.body.as_str()), ("A label", "Hi"));
        assert!(draft(&parcel("text/plain", " "), &clock).is_none());
    }

    #[test]
    fn links_for_a_client() {
        let one = Draft { to: "ada@example.org".into(), subject: "a b&c".into(), ..Draft::default() };
        assert_eq!(mailto(&one), "mailto:ada@example.org?subject=a%20b%26c");
        assert_eq!(mailto(&Draft::default()), "mailto:");
    }
}
