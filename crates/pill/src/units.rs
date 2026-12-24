//! The units that the user wants. Pills only use metric units inside, and convert what they show.

use crate::Settings;
use ostrobar_core::formats;
use ostrobar_protocol::message::Surroundings;

/// The units of an entry. They follow the entry's own `"units"`, then the config's, and then what is usual in
/// the language's country.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Units {
    pub is_fahrenheit: bool,
}

impl Units {
    pub fn new(surroundings: &Surroundings, settings: &Settings) -> Self {
        let formats = formats::pill_choice_first(settings, "units", &surroundings.units);
        Self { is_fahrenheit: formats::is_fahrenheit(&formats, &surroundings.locale) }
    }

    /// Turns degrees Celsius into what is shown, such as "12°" or "54°".
    pub fn format_temperature(self, celsius: f64) -> String {
        let degrees = formats::convert_celsius(celsius, self.is_fahrenheit);
        // The cast to a whole number avoids "-0°".
        format!("{}°", degrees.round() as i64)
    }

    /// The same with the unit, such as "54°C".
    pub fn temperature_with_unit(self, celsius: f64) -> String {
        format!("{}{}", self.format_temperature(celsius), if self.is_fahrenheit { "F" } else { "C" })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value as Json, json};

    #[test]
    fn a_pills_own_goes_before_the_configs_and_the_languages() {
        let to_object = |json: Json| json.as_object().cloned().unwrap_or_default();
        let format_temperature = |locale: &str, config_units: Json, pill_settings: Json| {
            let surroundings = Surroundings {
                locale: locale.into(),
                units: to_object(config_units),
                ..Surroundings::default()
            };
            Units::new(&surroundings, &to_object(pill_settings)).format_temperature(-0.4)
        };
        let (no_choice, fahrenheit) = (json!({ "temperature": "" }), json!({ "temperature": "fahrenheit" }));
        assert_eq!(format_temperature("sv_SE", no_choice.clone(), json!({})), "0°");
        assert_eq!(format_temperature("en_US", no_choice.clone(), json!({})), "31°");
        assert_eq!(format_temperature("sv_SE", fahrenheit.clone(), json!({})), "31°");
        assert_eq!(
            format_temperature("en_US", fahrenheit.clone(), json!({ "units": { "temperature": "celsius" } })),
            "0°"
        );
        assert_eq!(format_temperature("sv_SE", no_choice.clone(), json!({ "units": fahrenheit })), "31°");
        assert_eq!(format_temperature("sv_SE", json!({}), json!({ "units": no_choice })), "0°");
    }
}
