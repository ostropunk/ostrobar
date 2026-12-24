//! Reads routes in Google's encoded polyline format, which many services answer with.

/// Decodes a route into its points, as latitude and longitude. `precision` is the number of decimals that the
/// service uses. The route ends at the first part that can't be read, or that isn't a place on earth.
pub fn decode(text: &str, precision: i32) -> Vec<(f64, f64)> {
    let scale = 10_f64.powi(precision);
    let mut bytes = text.bytes();
    let mut next_number = || -> Option<i64> {
        let (mut value, mut shift) = (0_i64, 0);
        // A larger shift would move the bits out of the number.
        while shift <= 60 {
            let chunk = i64::from(bytes.next()?.checked_sub(63)?);
            value |= (chunk & 0x1f) << shift;
            shift += 5;
            if chunk < 0x20 {
                return Some(if value & 1 == 1 { !(value >> 1) } else { value >> 1 });
            }
        }
        None
    };
    let (mut latitude, mut longitude, mut points) = (0_i64, 0_i64, Vec::new());
    // Each point is written as the distance from the one before it.
    while let (Some(north), Some(east)) = (next_number(), next_number()) {
        (latitude, longitude) = (latitude.saturating_add(north), longitude.saturating_add(east));
        let point = (latitude as f64 / scale, longitude as f64 / scale);
        if point.0.abs() > 90.0 || point.1.abs() > 180.0 {
            break;
        }
        points.push(point);
    }
    points
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_route_is_read() {
        let route = decode("_p~iF~ps|U_ulLnnqC_mqNvxq`@", 5);
        assert_eq!(route, [(38.5, -120.2), (40.7, -120.95), (43.252, -126.453)]);
    }

    #[test]
    fn what_can_t_be_read_is_left_out() {
        for text in ["_p~iF", "\u{1}x", "~~~~~~~~~~~~~~~~~~", "é!~~~~~~~~~~~~~~~~~~~~"] {
            assert!(decode(text, 5).is_empty(), "{text}");
        }
    }
}
