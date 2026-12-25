//! Works out how the user wants times, dates and temperatures. The pills get the finished result, so they
//! don't have to know what is usual in each country.

use crate::{
    Object, clock,
    dates::{self, DateFormat},
};
use serde_json::{Value as Json, json};

/// Fills in everything in `"dateTime"` that is left open. In the result, `clock` is "12h" or "24h", `date` is
/// a pattern and `weekStart` is a weekday. `choices` is the pill's own `"dateTime"`, if it has one, followed by
/// the config's.
pub fn complete_date_time(choices: &[&Object], locale: &str) -> Object {
    let clock = if clock::is_twelve_hour(choices, locale) { "12h" } else { "24h" };
    into_object(json!({
        "clock": clock,
        "date": DateFormat::new(choices, locale).pattern(),
        "weekStart": dates::WEEKDAYS[usize::from(dates::week_start(choices, locale)) % 7],
        "weekNumbers": dates::has_week_numbers(choices),
    }))
}

/// Does the same for `"units"`. In the result, `temperature` is "celsius" or "fahrenheit".
pub fn complete_units(choices: &[&Object], locale: &str) -> Object {
    let temperature = if is_fahrenheit(choices, locale) { "fahrenheit" } else { "celsius" };
    into_object(json!({ "temperature": temperature }))
}

/// Whether temperatures are shown in Fahrenheit. The first of the `"units"` that says so decides. If none
/// does, it follows the country of the user's language.
pub fn is_fahrenheit(choices: &[&Object], locale: &str) -> bool {
    match choices.iter().find_map(|units| units.get("temperature")?.as_str().filter(|unit| !unit.is_empty()))
    {
        Some("fahrenheit") => true,
        Some("celsius") => false,
        _ => locale.ends_with("_US"),
    }
}

/// Converts a temperature from Celsius to Fahrenheit if `to_fahrenheit` is true.
pub fn convert_celsius(celsius: f64, to_fahrenheit: bool) -> f64 {
    if to_fahrenheit { celsius * 9.0 / 5.0 + 32.0 } else { celsius }
}

/// Returns the object under `key` in a pill's own settings, if there is one, followed by the one that is for
/// all pills.
pub fn pill_choice_first<'a>(
    pill_settings: &'a Object,
    key: &str,
    shared_choice: &'a Object,
) -> Vec<&'a Object> {
    pill_settings.get(key).and_then(Json::as_object).into_iter().chain([shared_choice]).collect()
}

/// Returns all the formats for a pill that uses the simple form, with the names of days and months that a
/// date pattern may need. `pill_settings` is the pill's settings.
pub fn formats_for_pill(pill_settings: &Object, date_time: &Object, units: &Object, locale: &str) -> Json {
    let date_format = DateFormat::new(&[], locale);
    let day_names =
        |pattern: &str| (0..7).map(|day| date_format.format_weekday(pattern, day)).collect::<Vec<_>>();
    let month_names =
        |pattern: &str| (1..=12).map(|month| date_format.format_month(pattern, month)).collect::<Vec<_>>();
    json!({
        "dateTime": self::complete_date_time(&pill_choice_first(pill_settings, "dateTime", date_time), locale),
        "units": self::complete_units(&pill_choice_first(pill_settings, "units", units), locale),
        "names": { "ddd": day_names("ddd"), "dddd": day_names("dddd"), "MMM": month_names("MMM"), "MMMM": month_names("MMMM"), "LLLL": month_names("LLLL") },
    })
}

fn into_object(value: Json) -> Object {
    match value {
        Json::Object(object) => object,
        _ => Object::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn object(json: Json) -> Object {
        into_object(json)
    }

    #[test]
    fn open_choices_follow_the_country() {
        let unset = object(json!({ "clock": "", "date": "", "weekStart": "", "weekNumbers": true }));
        let formats = |locale: &str| {
            (
                complete_date_time(&[&unset], locale),
                complete_units(&[&object(json!({ "temperature": "" }))], locale),
            )
        };
        let (swedish, celsius) = formats("sv_SE");
        assert_eq!((&swedish["clock"], &swedish["weekStart"]), (&json!("24h"), &json!("monday")));
        assert_eq!((&swedish["date"], &celsius["temperature"]), (&json!("yyyy-MM-dd"), &json!("celsius")));
        let (american, fahrenheit) = formats("en_US");
        assert_eq!((&american["clock"], &american["weekStart"]), (&json!("12h"), &json!("sunday")));
        assert_eq!(fahrenheit["temperature"], "fahrenheit");
    }

    #[test]
    fn completing_twice_changes_nothing() {
        for date in ["", "iso", "dmy", "mdy", "dots", "long", "language", "ddd d MMM"] {
            for locale in ["sv_SE", "en_US", "ja_JP", "pl_PL"] {
                let completed = complete_date_time(&[&object(json!({ "date": date }))], locale);
                assert_eq!(complete_date_time(&[&completed], locale), completed, "{date} {locale}");
            }
        }
    }

    #[test]
    fn a_pills_own_goes_before_the_users() {
        let pill_settings =
            object(json!({ "dateTime": { "clock": "12h" }, "units": { "temperature": "fahrenheit" } }));
        let formats = formats_for_pill(
            &pill_settings,
            &object(json!({ "clock": "24h", "date": "dmy" })),
            &Object::new(),
            "sv_SE",
        );
        assert_eq!(
            (&formats["dateTime"]["clock"], &formats["dateTime"]["date"]),
            (&json!("12h"), &json!("dd/MM/yyyy"))
        );
        assert_eq!(formats["units"]["temperature"], "fahrenheit");
        assert_eq!(
            (&formats["names"]["dddd"][1], &formats["names"]["MMMM"][0]),
            (&json!("måndag"), &json!("januari"))
        );
    }
}
