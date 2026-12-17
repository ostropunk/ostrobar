//! A trip as pills hand it to each other: GPX, a track for each leg, its ends with their names and times.

use jiff::Timestamp;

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

fn escaped(text: &str) -> String {
    let fine: String = text.chars().filter(|c| !c.is_control()).collect();
    fine.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

#[cfg(test)]
mod tests {
    use super::*;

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
