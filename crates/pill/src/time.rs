//! What time it is, and how the user's clock says it.

use crate::Settings;
use jiff::{Timestamp, tz::TimeZone};
use ostrobar_core::clock;
use ostrobar_protocol::message::Surroundings;
use std::time::{SystemTime, UNIX_EPOCH};

/// Milliseconds since 1970.
pub fn now() -> i64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    i64::try_from(since.as_millis()).unwrap_or(i64::MAX)
}

/// How an entry says times: its own `"dateTime"`, else the config's, else the language's.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Clock {
    pub twelve: bool,
}

impl Clock {
    pub fn new(surroundings: &Surroundings, settings: &Settings) -> Self {
        let own = settings.get("dateTime").and_then(|d| d.as_object()).cloned().unwrap_or_default();
        Self { twelve: clock::is_twelve(&[&own, &surroundings.date_time], &surroundings.locale) }
    }

    /// The time of day where the computer is: "14:05", "2:05 PM".
    pub fn time(self, ms: i64) -> String {
        let at = Timestamp::from_millisecond(ms).unwrap_or_default().to_zoned_datetime(TimeZone::system());
        clock::said(at.hour() as u16 * 60 + at.minute() as u16, self.twelve)
    }
}
