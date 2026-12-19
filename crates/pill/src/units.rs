//! Units as the user wants them. Within a pill everything's metric; only what's shown is turned.

use crate::Settings;
use ostrobar_protocol::message::Surroundings;
use serde_json::Value as Json;

/// An entry's own `"units"`, else the config's, else as the language's country has them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Units {
    pub fahrenheit: bool,
}

impl Units {
    pub fn new(surroundings: &Surroundings, settings: &Settings) -> Self {
        let own = settings.get("units").and_then(Json::as_object);
        let said = [own, Some(&surroundings.units)].into_iter().flatten().find_map(|units| {
            units.get("temperature").and_then(Json::as_str).filter(|said| !said.is_empty())
        });
        Self {
            fahrenheit: match said {
                Some("fahrenheit") => true,
                Some("celsius") => false,
                _ => surroundings.locale.ends_with("_US"),
            },
        }
    }

    /// Degrees Celsius as they're shown: "12°", "54°".
    pub fn temperature(self, celsius: f64) -> String {
        let shown = if self.fahrenheit { celsius * 9.0 / 5.0 + 32.0 } else { celsius };
        // (no "-0°")
        format!("{}°", shown.round() as i64)
    }

    /// And which: "54°C".
    pub fn temperature_in_full(self, celsius: f64) -> String {
        format!("{}{}", self.temperature(celsius), if self.fahrenheit { "F" } else { "C" })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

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
