//! A trip that one pill gives to another, as GPX. Each leg is a track, and its ends have names and times.

use jiff::Timestamp;

/// The most characters that are read of a name.
const MAX_TEXT_CHARACTERS: usize = 200;

/// The type of a trip that is sent.
pub const MIME_TYPE: &str = "application/gpx+xml";

pub struct Leg<'a> {
    /// The name of the line. It is empty for a walk.
    pub line: &'a str,
    /// The means of transport, such as "walk", "METRO" or "BUS".
    pub kind: &'a str,
    pub from: &'a str,
    pub to: &'a str,
    /// Milliseconds since 1970. None if it isn't known.
    pub start: Option<i64>,
    pub end: Option<i64>,
    /// The points along the way, each with its latitude first.
    pub points: &'a [(f64, f64)],
}

pub fn to_xml(name: &str, legs: &[Leg]) -> String {
    let tracks: String = legs.iter().map(track_xml).collect();
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<gpx version=\"1.1\" creator=\"ostrobar\" \
         xmlns=\"http://www.topografix.com/GPX/1/1\"><metadata><name>{}</name></metadata>{tracks}</gpx>\n",
        escape_xml(name)
    )
}

fn track_xml(leg: &Leg) -> String {
    let last = leg.points.len().saturating_sub(1);
    let point_xml = |(i, (lat, lon)): (usize, &(f64, f64))| {
        let details = match i {
            0 => point_details(leg.start, leg.from),
            _ if i == last => point_details(leg.end, leg.to),
            _ => String::new(),
        };
        format!("<trkpt lat=\"{lat}\" lon=\"{lon}\">{details}</trkpt>")
    };
    let points: String = leg.points.iter().enumerate().map(point_xml).collect();
    format!(
        "<trk><name>{}</name><type>{}</type><trkseg>{points}</trkseg></trk>",
        escape_xml(leg.line),
        escape_xml(leg.kind)
    )
}

fn point_details(time_ms: Option<i64>, name: &str) -> String {
    let timestamp = time_ms.and_then(|ms| Timestamp::from_second(ms.div_euclid(1000)).ok());
    let time = timestamp.map(|timestamp| format!("<time>{timestamp}</time>")).unwrap_or_default();
    format!("{time}<name>{}</name>", escape_xml(name))
}

/// Makes a route on the map shorter, so that it has at most `max_points` points, and at least two. It keeps the two ends and
/// points at even steps between them, and rounds them to about a metre.
pub fn limit_points(shape: impl IntoIterator<Item = (f64, f64)>, max_points: usize) -> Vec<(f64, f64)> {
    let round = |x: f64| (x * 1e5).round() / 1e5;
    let is_on_earth = |(lat, lon): &(f64, f64)| lat.abs() <= 90.0 && lon.abs() <= 180.0;
    let points: Vec<_> =
        shape.into_iter().filter(is_on_earth).map(|(lat, lon)| (round(lat), round(lon))).collect();
    if points.len() <= max_points {
        return points;
    }
    let step = (points.len() - 1) as f64 / (max_points - 1) as f64;
    (0..max_points).map(|i| points[(i as f64 * step).round_ties_even() as usize]).collect()
}

/// One leg of a trip that has been read.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ReadLeg {
    pub line: String,
    /// The means of transport, such as "walk", "METRO" or "BUS".
    pub kind: String,
    pub from: String,
    pub to: String,
    /// Milliseconds since 1970.
    pub start: Option<i64>,
    pub end: Option<i64>,
    pub points: Vec<(f64, f64)>,
}

/// Reads a trip's name and its legs, from both tracks and routes. Returns `None` if there are no positions in
/// the text.
pub fn read_trip(text: &str) -> Option<(String, Vec<ReadLeg>)> {
    let name = elements(text, "metadata").next().map(|(_, content)| element_text(content, "name"));
    let tracks = elements(text, "trk").map(|(_, content)| read_leg(content, "trkseg", "trkpt"));
    let routes = elements(text, "rte").map(|(_, content)| read_leg(content, "rtept", "rtept"));
    let legs: Vec<_> = tracks.chain(routes).flatten().collect();
    (!legs.is_empty()).then(|| (name.unwrap_or_default(), legs))
}

/// Reads one leg. Its name and type come before the first `points` element.
fn read_leg(content: &str, points_element: &str, point_element: &str) -> Option<ReadLeg> {
    let header = content.split(&format!("<{points_element}")).next().unwrap_or_default();
    let read_point = |(attributes, content): (&str, &str)| {
        let number = |name: &str| attribute(attributes, name)?.parse::<f64>().ok();
        let position = (number("lat")?, number("lon")?);
        let time = element_text(content, "time").parse::<Timestamp>().ok().map(Timestamp::as_millisecond);
        let is_on_earth = position.0.abs() <= 90.0 && position.1.abs() <= 180.0;
        is_on_earth.then(|| (position, time, element_text(content, "name")))
    };
    let read_points: Vec<_> = elements(content, point_element).filter_map(read_point).collect();
    let ((_, start, from), (_, end, to)) = (read_points.first()?.clone(), read_points.last()?.clone());
    let shape = read_points.iter().map(|(position, ..)| *position).collect();
    Some(ReadLeg {
        line: element_text(header, "name"),
        kind: element_text(header, "type"),
        from,
        to,
        start,
        end,
        points: shape,
    })
}

/// Finds each `<name …>…</name>` or `<name …/>` in a text, and returns its attributes and its content.
fn elements<'a>(text: &'a str, name: &'a str) -> impl Iterator<Item = (&'a str, &'a str)> {
    let (open, close) = (format!("<{name}"), format!("</{name}>"));
    let mut rest = text;
    std::iter::from_fn(move || {
        loop {
            rest = &rest[rest.find(&open)? + open.len()..];
            // Skip an element whose name is longer, and only starts with `name`.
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

/// Returns the text of the first element called `name`, without anything that could be markup.
fn element_text(text: &str, name: &str) -> String {
    let content = elements(text, name).next().map(|(_, content)| content.trim()).unwrap_or_default();
    let cdata = content.strip_prefix("<![CDATA[").and_then(|text| text.strip_suffix("]]>"));
    let text_inside = match cdata {
        Some(plain) => plain.to_owned(),
        None => {
            let entities = [("&lt;", "<"), ("&gt;", ">"), ("&quot;", "\""), ("&apos;", "'"), ("&amp;", "&")];
            entities.iter().fold(content.to_owned(), |text, (entity, letter)| text.replace(entity, letter))
        }
    };
    text_inside.chars().filter(|c| !c.is_control()).take(MAX_TEXT_CHARACTERS).collect()
}

fn escape_xml(text: &str) -> String {
    let printable: String = text.chars().filter(|c| !c.is_control()).collect();
    printable.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_written_can_be_read() {
        let (shape, start_ms) = ([(59.3, 18.1), (59.32, 18.12)], 1_796_369_400_000);
        let walk = Leg {
            line: "",
            kind: "walk",
            from: "",
            to: "A & <B>",
            start: Some(start_ms),
            end: None,
            points: &shape,
        };
        let ride = Leg { line: "14", kind: "METRO", from: "A & <B>", to: "C", ..walk };
        let (name, legs) = read_trip(&to_xml("To C", &[walk, ride])).expect("a trip");
        assert_eq!((name.as_str(), legs.len()), ("To C", 2));
        assert_eq!(
            (legs[0].kind.as_str(), legs[0].to.as_str(), legs[0].start),
            ("walk", "A & <B>", Some(start_ms))
        );
        assert_eq!(legs[0].end, None);
        assert_eq!((legs[1].line.as_str(), &legs[1].points[..]), ("14", &shape[..]));
    }

    #[test]
    fn others_are_read_too() {
        let route = "<gpx><rte><name><![CDATA[A <b>]]></name><rtept lon='18.1' lat='59.3'/><rtept lat=\"95\" lon=\"1\"/></rte></gpx>";
        let (name, legs) = read_trip(route).expect("a route");
        assert_eq!(
            (name.as_str(), legs[0].line.as_str(), &legs[0].points[..]),
            ("", "A <b>", &[(59.3, 18.1)][..])
        );
        assert!(
            read_trip("<gpx><trk><trkseg></trkseg></trk></gpx>").is_none() && read_trip("<trk").is_none()
        );
    }

    #[test]
    fn a_trip_is_written() {
        let leg = Leg {
            line: "14",
            kind: "METRO",
            from: "A & B",
            to: "C",
            start: Some(1_796_369_400_000),
            end: Some(1_796_369_460_000),
            points: &[(59.3, 18.1), (59.31, 18.11), (59.32, 18.12)],
        };
        let gpx_text = to_xml("Trip to <C>", &[leg]);
        assert!(gpx_text.contains(
            "<metadata><name>Trip to &lt;C&gt;</name></metadata><trk><name>14</name><type>METRO</type>"
        ));
        assert!(gpx_text.contains(
            "<trkpt lat=\"59.3\" lon=\"18.1\"><time>2026-12-04T07:30:00Z</time><name>A &amp; B</name></trkpt><trkpt lat=\"59.31\" lon=\"18.11\"></trkpt>"
        ));
        assert!(
            gpx_text.contains("<time>2026-12-04T07:31:00Z</time><name>C</name></trkpt></trkseg></trk></gpx>")
        );
    }
}
