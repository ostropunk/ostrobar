//! A place that one pill gives to another. It is written as a `geo:` address (RFC 5870), with the name in
//! `q`.

#[derive(Debug, Clone, PartialEq)]
pub struct GeoAddress {
    pub lat: f64,
    pub lon: f64,
    pub name: String,
}

impl GeoAddress {
    /// Returns `None` if the text isn't a `geo:` address, or if it only has a street address and no position.
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.trim();
        let after_scheme =
            text.get(..4).filter(|scheme| scheme.eq_ignore_ascii_case("geo:")).map(|_| &text[4..])?;
        let (position, query) = after_scheme.split_once('?').unwrap_or((after_scheme, ""));
        let (lat, lon) = parse_position(position.split(';').next()?)?;
        let name = query
            .split('&')
            .find_map(|parameter| parameter.strip_prefix("q="))
            .map(percent_decode)
            .unwrap_or_default();
        // Some apps put the position in `q`, as in "geo:0,0?q=59.3,18.1(Name)".
        let position_and_name = name.strip_suffix(')').and_then(|name| name.split_once('('));
        if let Some(((lat, lon), name)) =
            position_and_name.and_then(|(position, name)| Some((parse_position(position)?, name)))
        {
            return Some(Self { lat, lon, name: name.into() });
        }
        let has_no_position = lat == 0.0 && lon == 0.0 && !name.is_empty();
        (!has_no_position).then_some(Self { lat, lon, name })
    }

    pub fn to_uri(&self) -> String {
        let position = format!("geo:{},{}", self.lat, self.lon);
        if self.name.is_empty() { position } else { format!("{position}?q={}", percent_encode(&self.name)) }
    }

    /// Writes the place for the map apps on a phone. They search for what is in `q`, so with only a name there
    /// they would show other places with that name.
    pub fn to_uri_for_apps(&self) -> String {
        let position = format!("{},{}", self.lat, self.lon);
        let name =
            if self.name.is_empty() { String::new() } else { format!("({})", percent_encode(&self.name)) };
        format!("geo:{position}?q={position}{name}")
    }
}

fn percent_encode(text: &str) -> String {
    let encode_byte = |byte: u8| match byte {
        b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => char::from(byte).to_string(),
        _ => format!("%{byte:02X}"),
    };
    text.bytes().map(encode_byte).collect()
}

/// Reads "59.3,18.1". A height after them is ignored.
fn parse_position(text: &str) -> Option<(f64, f64)> {
    let mut numbers = text.split(',').map(str::parse::<f64>);
    let (lat, lon) = (numbers.next()?.ok()?, numbers.next()?.ok()?);
    (lat.abs() <= 90.0 && lon.abs() <= 180.0).then_some((lat, lon))
}

fn percent_decode(text: &str) -> String {
    let mut bytes = Vec::new();
    let mut rest = text.as_bytes();
    while let [first, after @ ..] = rest {
        rest = after;
        let digits = after.get(..2).and_then(|digits| str::from_utf8(digits).ok());
        match (first, digits.and_then(|hex_digits| u8::from_str_radix(hex_digits, 16).ok())) {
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
        let place = GeoAddress { lat: 59.33, lon: -18.1, name: "Söder & (malm)+1%".into() };
        assert_eq!(GeoAddress::parse(&place.to_uri()), Some(place.clone()));
        assert_eq!(GeoAddress::parse(&place.to_uri_for_apps()), Some(place));
        let old_cafe = GeoAddress { lat: 59.33, lon: 18.1, name: "Café (old)".into() };
        assert_eq!(old_cafe.to_uri_for_apps(), "geo:59.33,18.1?q=59.33,18.1(Caf%C3%A9%20%28old%29)");
        assert_eq!(GeoAddress::parse(&old_cafe.to_uri_for_apps()), Some(old_cafe));
        let unnamed = GeoAddress { lat: 59.33, lon: 18.1, name: String::new() };
        assert_eq!(unnamed.to_uri_for_apps(), "geo:59.33,18.1?q=59.33,18.1");
    }

    #[test]
    fn a_place_is_read() {
        let parse = |text| GeoAddress::parse(text).map(|address| (address.lat, address.lon, address.name));
        assert_eq!(parse("geo:59.3,18.1"), Some((59.3, 18.1, String::new())));
        assert_eq!(parse("GEO:-1,2.5,30;u=9?z=3&q=S%C3%B6der+malm"), Some((-1.0, 2.5, "Söder malm".into())));
        assert_eq!(parse("geo:0,0?q=59.3,18.1(Home)"), Some((59.3, 18.1, "Home".into())));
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
            assert_eq!(parse(text), None, "{text}");
        }
        assert_eq!(parse("geo:1,2?q=100%"), Some((1.0, 2.0, "100%".into())));
    }
}
