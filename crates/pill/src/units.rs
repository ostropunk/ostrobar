//! The units that the user wants. Pills only use metric units inside, and convert what they show.

use crate::Settings;
use ostrobar_core::formats;
use ostrobar_protocol::message::Surroundings;

/// The units of an entry. They follow the entry's own `"units"`, then the config's, and then what is usual in
/// the language's country.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Units {
    pub fahrenheit: bool,
}

impl Units {
    pub fn new(surroundings: &Surroundings, settings: &Settings) -> Self {
        let formats = formats::pill_choice_first(settings, "units", &surroundings.units);
        Self { fahrenheit: formats::is_fahrenheit(&formats, &surroundings.locale) }
    }

    /// Turns degrees Celsius into what is shown, such as "12°" or "54°".
    pub fn temperature(self, celsius: f64) -> String {
        let degrees = formats::convert_celsius(celsius, self.fahrenheit);
        // The cast to a whole number avoids "-0°".
        format!("{}°", degrees.round() as i64)
    }

    /// The same with the unit, such as "54°C".
    pub fn temperature_with_unit(self, celsius: f64) -> String {
        format!("{}{}", self.temperature(celsius), if self.fahrenheit { "F" } else { "C" })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value as Json, json};

    #[test]
    fn a_pills_own_goes_before_the_configs_and_the_languages() {
        let object = |json: Json| json.as_object().cloned().unwrap_or_default();
        let shown = |locale: &str, config: Json, own: Json| {
            let surroundings =
                Surroundings { locale: locale.into(), units: object(config), ..Surroundings::default() };
            Units::new(&surroundings, &object(own)).temperature(-0.4)
        };
        let (none, f) = (json!({ "temperature": "" }), json!({ "temperature": "fahrenheit" }));
        assert_eq!(shown("sv_SE", none.clone(), json!({})), "0°");
        assert_eq!(shown("en_US", none.clone(), json!({})), "31°");
        assert_eq!(shown("sv_SE", f.clone(), json!({})), "31°");
        assert_eq!(shown("en_US", f.clone(), json!({ "units": { "temperature": "celsius" } })), "0°");
        assert_eq!(shown("sv_SE", none.clone(), json!({ "units": f })), "31°");
        assert_eq!(shown("sv_SE", json!({}), json!({ "units": none })), "0°");
    }
}
