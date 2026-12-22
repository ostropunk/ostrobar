//! How the user has times, dates and temperatures, worked out: what a pill is told says it all, and nobody else has to know
//! how a country writes them.

use crate::{
    Object, clock,
    dates::{self, Dates},
};
use serde_json::{Value as Json, json};

/// `"dateTime"` with nothing left open: `clock` is "12h" or "24h", `date` a pattern and `weekStart` a weekday. `all`: a pill's
/// own, if it has one, then the config's.
pub fn date_time(all: &[&Object], locale: &str) -> Object {
    let clock = if clock::is_twelve(all, locale) { "12h" } else { "24h" };
    object(json!({
        "clock": clock,
        "date": Dates::new(all, locale).pattern(),
        "weekStart": dates::WEEKDAYS[usize::from(dates::week_start(all, locale)) % 7],
        "weekNumbers": dates::week_numbers(all),
    }))
}

/// The same of `"units"`: `temperature` is "celsius" or "fahrenheit".
pub fn units(all: &[&Object], locale: &str) -> Object {
    let temperature = if is_fahrenheit(all, locale) { "fahrenheit" } else { "celsius" };
    object(json!({ "temperature": temperature }))
}

/// The first that says so, else as the language's country has it.
pub fn is_fahrenheit(all: &[&Object], locale: &str) -> bool {
    match all.iter().find_map(|units| units.get("temperature")?.as_str().filter(|said| !said.is_empty())) {
        Some("fahrenheit") => true,
        Some("celsius") => false,
        _ => locale.ends_with("_US"),
    }
}

/// Degrees Celsius, in the one or the other.
pub fn degrees(celsius: f64, fahrenheit: bool) -> f64 {
    if fahrenheit { celsius * 9.0 / 5.0 + 32.0 } else { celsius }
}

/// What a pill's own settings have under a key, then everybody's.
pub fn own_first<'a>(own: &'a Object, key: &str, all: &'a Object) -> Vec<&'a Object> {
    own.get(key).and_then(Json::as_object).into_iter().chain([all]).collect()
}

/// All of it for a pill of the simple form, with the names a date's pattern may need. `own`: the pill's settings.
pub fn told(own: &Object, date_time: &Object, units: &Object, locale: &str) -> Json {
    let names = Dates::new(&[], locale);
    let of_days = |pattern: &str| (0..7).map(|day| names.of_weekday(pattern, day)).collect::<Vec<_>>();
    let of_months = |pattern: &str| (1..=12).map(|month| names.of_month(pattern, month)).collect::<Vec<_>>();
    json!({
        "dateTime": self::date_time(&own_first(own, "dateTime", date_time), locale),
        "units": self::units(&own_first(own, "units", units), locale),
        "names": { "ddd": of_days("ddd"), "dddd": of_days("dddd"), "MMM": of_months("MMM"), "MMMM": of_months("MMMM"), "LLLL": of_months("LLLL") },
    })
}

fn object(all: Json) -> Object {
    match all {
        Json::Object(all) => all,
        _ => Object::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(json: Json) -> Object {
        object(json)
    }

    #[test]
    fn what_is_left_open_is_the_countrys() {
        let open = of(json!({ "clock": "", "date": "", "weekStart": "", "weekNumbers": true }));
        let all =
            |locale: &str| (date_time(&[&open], locale), units(&[&of(json!({ "temperature": "" }))], locale));
        let (swedish, celsius) = all("sv_SE");
        assert_eq!((&swedish["clock"], &swedish["weekStart"]), (&json!("24h"), &json!("monday")));
        assert_eq!((&swedish["date"], &celsius["temperature"]), (&json!("yyyy-MM-dd"), &json!("celsius")));
        let (american, fahrenheit) = all("en_US");
        assert_eq!((&american["clock"], &american["weekStart"]), (&json!("12h"), &json!("sunday")));
        assert_eq!(fahrenheit["temperature"], "fahrenheit");
    }

    #[test]
    fn worked_out_again_it_is_the_same() {
        for said in ["", "iso", "dmy", "mdy", "dots", "long", "language", "ddd d MMM"] {
            for locale in ["sv_SE", "en_US", "ja_JP", "pl_PL"] {
                let once = date_time(&[&of(json!({ "date": said }))], locale);
                assert_eq!(date_time(&[&once], locale), once, "{said} {locale}");
            }
        }
    }

    #[test]
    fn a_pills_own_goes_before_the_users() {
        let own = of(json!({ "dateTime": { "clock": "12h" }, "units": { "temperature": "fahrenheit" } }));
        let all = told(&own, &of(json!({ "clock": "24h", "date": "dmy" })), &Object::new(), "sv_SE");
        assert_eq!(
            (&all["dateTime"]["clock"], &all["dateTime"]["date"]),
            (&json!("12h"), &json!("dd/MM/yyyy"))
        );
        assert_eq!(all["units"]["temperature"], "fahrenheit");
        assert_eq!(
            (&all["names"]["dddd"][1], &all["names"]["MMMM"][0]),
            (&json!("måndag"), &json!("januari"))
        );
    }
}
