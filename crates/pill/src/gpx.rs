//! A trip as pills hand it to each other: GPX, a track for each leg, its ends with their names and times.

use jiff::Timestamp;

/// More of a name isn't read.
const LONGEST: usize = 200;

pub struct Leg<'a> {
    /// The line's name; empty for a walk.
    pub line: &'a str,
    /// "walk", "METRO", "BUS".
    pub kind: &'a str,
    pub from: &'a str,
    pub to: &'a str,
    /// Milliseconds since 1970.
    pub start: i64,
    pub end: i64,
    /// Latitude first.
    pub shape: &'a [(f64, f64)],
}

pub fn write(name: &str, legs: &[Leg]) -> String {
    let tracks: String = legs.iter().map(track).collect();
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<gpx version=\"1.1\" creator=\"ostrobar\" \
         xmlns=\"http://www.topografix.com/GPX/1/1\"><metadata><name>{}</name></metadata>{tracks}</gpx>\n",
        escaped(name)
    )
}

fn track(leg: &Leg) -> String {
    let last = leg.shape.len().saturating_sub(1);
    let point = |(i, (lat, lon)): (usize, &(f64, f64))| {
        let end = match i {
            0 => said(leg.start, leg.from),
            _ if i == last => said(leg.end, leg.to),
            _ => String::new(),
        };
        format!("<trkpt lat=\"{lat}\" lon=\"{lon}\">{end}</trkpt>")
    };
    let points: String = leg.shape.iter().enumerate().map(point).collect();
    format!(
        "<trk><name>{}</name><type>{}</type><trkseg>{points}</trkseg></trk>",
        escaped(leg.line),
        escaped(leg.kind)
    )
}

fn said(at: i64, name: &str) -> String {
    let at = Timestamp::from_second(at.div_euclid(1000)).unwrap_or_default();
    format!("<time>{at}</time><name>{}</name>", escaped(name))
}

/// A leg of a trip that was read.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Part {
    pub line: String,
    /// "walk", "METRO", "BUS".
    pub kind: String,
    pub from: String,
    pub to: String,
    /// Milliseconds since 1970.
    pub start: Option<i64>,
    pub end: Option<i64>,
    pub shape: Vec<(f64, f64)>,
}

/// A trip's name and its legs, from tracks and routes. None: there's no place in it.
pub fn read(text: &str) -> Option<(String, Vec<Part>)> {
    let name = elements(text, "metadata").next().map(|(_, inside)| said_in(inside, "name"));
    let tracks = elements(text, "trk").map(|(_, inside)| part(inside, "trkseg", "trkpt"));
    let routes = elements(text, "rte").map(|(_, inside)| part(inside, "rtept", "rtept"));
    let legs: Vec<_> = tracks.chain(routes).flatten().collect();
    (!legs.is_empty()).then(|| (name.unwrap_or_default(), legs))
}

/// One: what's said of it is before its first `points`.
fn part(inside: &str, points: &str, point: &str) -> Option<Part> {
    let about = inside.split(&format!("<{points}")).next().unwrap_or_default();
    let one = |(attributes, inside): (&str, &str)| {
        let number = |name: &str| attribute(attributes, name)?.parse::<f64>().ok();
        let at = (number("lat")?, number("lon")?);
        let time = said_in(inside, "time").parse::<Timestamp>().ok().map(Timestamp::as_millisecond);
        let on_earth = at.0.abs() <= 90.0 && at.1.abs() <= 180.0;
        on_earth.then(|| (at, time, said_in(inside, "name")))
    };
    let all: Vec<_> = elements(inside, point).filter_map(one).collect();
    let ((_, start, from), (_, end, to)) = (all.first()?.clone(), all.last()?.clone());
    let shape = all.iter().map(|(at, ..)| *at).collect();
    Some(Part { line: said_in(about, "name"), kind: said_in(about, "type"), from, to, start, end, shape })
}

/// Each `<name …>…</name>` or `<name …/>` in a text: its attributes, and what's in it.
fn elements<'a>(text: &'a str, name: &'a str) -> impl Iterator<Item = (&'a str, &'a str)> {
    let (open, close) = (format!("<{name}"), format!("</{name}>"));
    let mut rest = text;
    std::iter::from_fn(move || {
        loop {
            rest = &rest[rest.find(&open)? + open.len()..];
            // (not one whose name only starts so)
            if !rest.starts_with([' ', '\t', '\r', '\n', '>', '/']) {
                continue;
            }
            let (attributes, after) = rest.split_once('>')?;
            if let Some(attributes) = attributes.strip_suffix('/') {
                rest = after;
                return Some((attributes, ""));
            }
            let end = after.find(&close)?;
            rest = &after[end + close.len()..];
            return Some((attributes, &after[..end]));
        }
    })
}

fn attribute<'a>(attributes: &'a str, name: &str) -> Option<&'a str> {
    let (_, after) = attributes.split_once(&format!(" {name}="))?;
    let quote = after.chars().next().filter(|c| matches!(c, '"' | '\''))?;
    after[1..].split(quote).next()
}

/// The text of the first `name` in it, without what could be markup.
fn said_in(text: &str, name: &str) -> String {
    let inside = elements(text, name).next().map(|(_, inside)| inside.trim()).unwrap_or_default();
    let plain = inside.strip_prefix("<![CDATA[").and_then(|text| text.strip_suffix("]]>"));
    let said = match plain {
        Some(plain) => plain.to_owned(),
        None => {
            let names = [("&lt;", "<"), ("&gt;", ">"), ("&quot;", "\""), ("&apos;", "'"), ("&amp;", "&")];
            names.iter().fold(inside.to_owned(), |text, (name, letter)| text.replace(name, letter))
        }
    };
    said.chars().filter(|c| !c.is_control()).take(LONGEST).collect()
}

fn escaped(text: &str) -> String {
    let fine: String = text.chars().filter(|c| !c.is_control()).collect();
    fine.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_written_can_be_read() {
        let (shape, at) = ([(59.3, 18.1), (59.32, 18.12)], 1_796_369_400_000);
        let walk = Leg { line: "", kind: "walk", from: "", to: "A & <B>", start: at, end: at, shape: &shape };
        let ride = Leg { line: "14", kind: "METRO", from: "A & <B>", to: "C", ..walk };
        let (name, legs) = read(&write("To C", &[walk, ride])).expect("a trip");
        assert_eq!((name.as_str(), legs.len()), ("To C", 2));
        assert_eq!(
            (legs[0].kind.as_str(), legs[0].to.as_str(), legs[0].start),
            ("walk", "A & <B>", Some(at))
        );
        assert_eq!((legs[1].line.as_str(), &legs[1].shape[..]), ("14", &shape[..]));
    }

    #[test]
    fn others_are_read_too() {
        let route = "<gpx><rte><name><![CDATA[A <b>]]></name><rtept lon='18.1' lat='59.3'/><rtept lat=\"95\" lon=\"1\"/></rte></gpx>";
        let (name, legs) = read(route).expect("a route");
        assert_eq!(
            (name.as_str(), legs[0].line.as_str(), &legs[0].shape[..]),
            ("", "A <b>", &[(59.3, 18.1)][..])
        );
        assert!(read("<gpx><trk><trkseg></trkseg></trk></gpx>").is_none() && read("<trk").is_none());
    }

    #[test]
    fn a_trip_is_written() {
        let leg = Leg {
            line: "14",
            kind: "METRO",
            from: "A & B",
            to: "C",
            start: 1_796_369_400_000,
            end: 1_796_369_460_000,
            shape: &[(59.3, 18.1), (59.31, 18.11), (59.32, 18.12)],
        };
        let written = write("Trip to <C>", &[leg]);
        assert!(written.contains(
            "<metadata><name>Trip to &lt;C&gt;</name></metadata><trk><name>14</name><type>METRO</type>"
        ));
        assert!(written.contains(
            "<trkpt lat=\"59.3\" lon=\"18.1\"><time>2026-12-04T07:30:00Z</time><name>A &amp; B</name></trkpt><trkpt lat=\"59.31\" lon=\"18.11\"></trkpt>"
        ));
        assert!(
            written.contains("<time>2026-12-04T07:31:00Z</time><name>C</name></trkpt></trkseg></trk></gpx>")
        );
    }
}
