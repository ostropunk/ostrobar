//! A place that one pill gives to another. It is written as a `geo:` address (RFC 5870), with the name in
//! `q`.

#[derive(Debug, Clone, PartialEq)]
pub struct Geo {
    pub lat: f64,
    pub lon: f64,
    pub name: String,
}

impl Geo {
    /// Returns `None` if the text isn't a `geo:` address, or if it only has a street address and no position.
    pub fn read(text: &str) -> Option<Self> {
        let text = text.trim();
        let rest = text.get(..4).filter(|scheme| scheme.eq_ignore_ascii_case("geo:")).map(|_| &text[4..])?;
        let (at, asks) = rest.split_once('?').unwrap_or((rest, ""));
        let (lat, lon) = pair(at.split(';').next()?)?;
        let name = asks.split('&').find_map(|ask| ask.strip_prefix("q=")).map(decoded).unwrap_or_default();
        // Some apps put the position in `q`, as in "geo:0,0?q=59.3,18.1(Name)".
        let inside = name.strip_suffix(')').and_then(|name| name.split_once('('));
        if let Some(((lat, lon), name)) = inside.and_then(|(at, name)| Some((pair(at)?, name))) {
            return Some(Self { lat, lon, name: name.into() });
        }
        let nowhere = lat == 0.0 && lon == 0.0 && !name.is_empty();
        (!nowhere).then_some(Self { lat, lon, name })
    }

    pub fn write(&self) -> String {
        let at = format!("geo:{},{}", self.lat, self.lon);
        if self.name.is_empty() { at } else { format!("{at}?q={}", encoded(&self.name)) }
    }

    /// Writes the place for the map apps on a phone. They search for what is in `q`, so with only a name there
    /// they would show other places with that name.
    pub fn write_for_apps(&self) -> String {
        let at = format!("{},{}", self.lat, self.lon);
        let name = if self.name.is_empty() { String::new() } else { format!("({})", encoded(&self.name)) };
        format!("geo:{at}?q={at}{name}")
    }
}

fn encoded(text: &str) -> String {
    let one = |byte: u8| match byte {
        b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => char::from(byte).to_string(),
        _ => format!("%{byte:02X}"),
    };
    text.bytes().map(one).collect()
}

/// Reads "59.3,18.1". A height after them is ignored.
fn pair(text: &str) -> Option<(f64, f64)> {
    let mut numbers = text.split(',').map(str::parse::<f64>);
    let (lat, lon) = (numbers.next()?.ok()?, numbers.next()?.ok()?);
    (lat.abs() <= 90.0 && lon.abs() <= 180.0).then_some((lat, lon))
}

fn decoded(text: &str) -> String {
    let mut bytes = Vec::new();
    let mut rest = text.as_bytes();
    while let [first, after @ ..] = rest {
        rest = after;
        let hex = after.get(..2).and_then(|two| str::from_utf8(two).ok());
        match (first, hex.and_then(|hex| u8::from_str_radix(hex, 16).ok())) {
            (b'%', Some(byte)) => {
                bytes.push(byte);
                rest = &after[2..];
            }
            (b'+', _) => bytes.push(b' '),
            _ => bytes.push(*first),
        }
    }
    String::from_utf8_lossy(&bytes).trim().chars().filter(|c| !c.is_control()).take(200).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_place_thats_written_is_read_again() {
        let place = Geo { lat: 59.33, lon: -18.1, name: "Söder & (malm)+1%".into() };
        assert_eq!(Geo::read(&place.write()), Some(place.clone()));
        assert_eq!(Geo::read(&place.write_for_apps()), Some(place));
        let old = Geo { lat: 59.33, lon: 18.1, name: "Café (old)".into() };
        assert_eq!(old.write_for_apps(), "geo:59.33,18.1?q=59.33,18.1(Caf%C3%A9%20%28old%29)");
        assert_eq!(Geo::read(&old.write_for_apps()), Some(old));
        let unnamed = Geo { lat: 59.33, lon: 18.1, name: String::new() };
        assert_eq!(unnamed.write_for_apps(), "geo:59.33,18.1?q=59.33,18.1");
    }

    #[test]
    fn a_place_is_read() {
        let read = |text| Geo::read(text).map(|geo| (geo.lat, geo.lon, geo.name));
        assert_eq!(read("geo:59.3,18.1"), Some((59.3, 18.1, String::new())));
        assert_eq!(read("GEO:-1,2.5,30;u=9?z=3&q=S%C3%B6der+malm"), Some((-1.0, 2.5, "Söder malm".into())));
        assert_eq!(read("geo:0,0?q=59.3,18.1(Home)"), Some((59.3, 18.1, "Home".into())));
        for text in [
            "",
            "geo:",
            "geo:1",
            "geo:91,0",
            "geo:a,b",
            "geo:NaN,0",
            "geo:0,0?q=Storgatan",
            "é:59,18",
            "https://x",
        ] {
            assert_eq!(read(text), None, "{text}");
        }
        assert_eq!(read("geo:1,2?q=100%"), Some((1.0, 2.0, "100%".into())));
    }
}
