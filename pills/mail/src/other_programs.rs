//! What has to do with things outside the pill: what other pills send to be mailed, and the mail program that
//! is used when the pill isn't on the bar.

use crate::draft::Draft;
use ostrobar_pill::{
    CalendarEvent, DateTimeFormat, GeoUri, TerminalWindow,
    compositor::{self, Command},
    launch, launch_in_terminal,
    web::percent_encode,
};
use ostrobar_protocol::message::Parcel;

pub const ACCEPTED_TYPES: [&str; 4] = ["geo", "text/plain", "text/uri-list", "text/calendar"];
/// The class of aerc's window. The pill finds the window by it, and the user's window rules can match it.
const WINDOW_CLASS: &str = "ostrobar-mail";
/// The most characters that are used of a text from another pill.
const MAX_TEXT_CHARS: usize = 100_000;

/// Creates a new mail from what another pill sent. Returns `None` if there is nothing in it to use.
pub fn draft_from_parcel(parcel: &Parcel, date_time_format: &DateTimeFormat) -> Option<Draft> {
    let label = parcel.label.clone();
    let (title, body) = match parcel.kind.as_str() {
        "geo" => {
            let place = GeoUri::parse(&parcel.data)?;
            let map_position = format!("{:.5}/{:.5}", place.lat, place.lon);
            let (lat, lon) = (place.lat, place.lon);
            let link =
                format!("https://www.openstreetmap.org/?mlat={lat:.5}&mlon={lon:.5}#map=17/{map_position}");
            let title = if place.name.is_empty() { label } else { place.name.clone() };
            (
                title,
                [place.name, link].into_iter().filter(|text| !text.is_empty()).collect::<Vec<_>>().join("\n"),
            )
        }
        "text/calendar" => {
            let event = CalendarEvent::from_ical(&parcel.data)?;
            let (start_day, end_day) = (
                date_time_format.date_with_year_at(event.start),
                date_time_format.date_with_year_at(event.end),
            );
            let event_time = match () {
                () if event.is_all_day => start_day,
                () if event.end <= event.start => {
                    format!("{start_day} {}", date_time_format.time(event.start))
                }
                () if start_day == end_day => {
                    format!(
                        "{start_day} {}–{}",
                        date_time_format.time(event.start),
                        date_time_format.time(event.end)
                    )
                }
                () => {
                    format!(
                        "{start_day} {} – {end_day} {}",
                        date_time_format.time(event.start),
                        date_time_format.time(event.end)
                    )
                }
            };
            let title = if event.title.is_empty() { label } else { event.title.clone() };
            let lines = [event.title, event_time, event.location];
            (title, lines.into_iter().filter(|line| !line.is_empty()).collect::<Vec<_>>().join("\n"))
        }
        _ => (label, parcel.data.chars().take(MAX_TEXT_CHARS).collect()),
    };
    let (subject, body) = (title.split_whitespace().collect::<Vec<_>>().join(" "), body);
    (!body.trim().is_empty()).then(|| Draft { subject, body, ..Draft::default() })
}

/// Writes the draft as a link, such as "mailto:ada@example.org?subject=Lunch".
pub fn mailto_link(draft: &Draft) -> String {
    let fields = [("subject", &draft.subject), ("body", &draft.body)];
    let parameters = fields
        .iter()
        .filter(|(_, text)| !text.is_empty())
        .map(|(name, text)| format!("{name}={}", percent_encode(text)));
    let query = parameters.collect::<Vec<_>>().join("&");
    let recipients = if draft.to.contains('@') { draft.to.trim() } else { "" };
    format!("mailto:{recipients}{}{query}", if query.is_empty() { "" } else { "?" })
}

/// Opens the user's mail program with a link. If the link is empty and the program already has a window, that
/// window gets the focus instead.
pub fn open_mail_program(mail_program: &str, link: &str) {
    if link.is_empty() && focus_window(mail_program) {
        return;
    }
    if mail_program == "aerc" {
        let arguments: Vec<_> = ["aerc", link].into_iter().filter(|argument| !argument.is_empty()).collect();
        return launch_in_terminal(
            &arguments,
            &TerminalWindow { class: WINDOW_CLASS, title: "aerc", ..TerminalWindow::default() },
        );
    }
    let arguments: Vec<_> =
        mail_program.split_whitespace().chain([link]).filter(|argument| !argument.is_empty()).collect();
    launch(&arguments);
}

fn focus_window(mail_program: &str) -> bool {
    let program =
        mail_program.split_whitespace().next().unwrap_or_default().rsplit('/').next().unwrap_or_default();
    let app_ids: &[&str] = match program {
        "aerc" => &[WINDOW_CLASS],
        "thunderbird" => &["thunderbird", "org.mozilla.thunderbird", "net.thunderbird.thunderbird"],
        other => &[other],
    };
    let Some(compositor) = compositor::current() else { return false };
    let state = compositor.state().unwrap_or_default();
    let window = state
        .windows
        .iter()
        .find(|window| app_ids.iter().any(|app_id| window.app_id.eq_ignore_ascii_case(app_id)));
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
        let date_time_format = DateTimeFormat::new(&Default::default(), &Default::default());
        let place = draft_from_parcel(&parcel("geo", "geo:59.5,18.25?q=Caf%C3%A9"), &date_time_format)
            .expect("a draft");
        assert_eq!(place.subject, "Café");
        assert!(place.body.starts_with("Café\nhttps://www.openstreetmap.org/?mlat=59.50000&mlon=18.25000"));
        let text = draft_from_parcel(&parcel("text/plain", "Hi"), &date_time_format).expect("a draft");
        assert_eq!((text.subject.as_str(), text.body.as_str()), ("A label", "Hi"));
        assert!(draft_from_parcel(&parcel("text/plain", " "), &date_time_format).is_none());
    }

    #[test]
    fn links_for_a_client() {
        let draft = Draft { to: "ada@example.org".into(), subject: "a b&c".into(), ..Draft::default() };
        assert_eq!(mailto_link(&draft), "mailto:ada@example.org?subject=a%20b%26c");
        assert_eq!(mailto_link(&Draft::default()), "mailto:");
    }
}
