//! Tests the texts of a language: texts that are missing, numbers, and singular and plural forms.

use ostrobar_core::{
    Object,
    language::{Language, is_code, plural_form},
    problem::TextValue,
};
use serde_json::{Value, json};

fn object(value: Value) -> Object {
    value.as_object().cloned().unwrap_or_default()
}

fn swedish() -> Language {
    let swedish_file = object(json!({ "locale": "sv_SE", "decimal": ",", "text": {
        "close": "Stäng", "empty": "", "wide": "{width} cm av {name}", "says": "Läget: {why}",
        "minutes": { "one": "{count} minut", "other": "{count} minuter" }, "none": {}
    } }));
    let english_file = object(json!({ "text": {
        "close": "Close", "empty": "Empty", "only": "Only", "none": { "one": "one left", "other": "{count} left" }
    } }));
    Language::new("sv", &swedish_file, &english_file)
}

#[test]
fn what_a_language_lacks_is_in_english() {
    let text = |key| swedish().t(key, &[]);
    assert_eq!(
        [text("close"), text("empty"), text("only"), text("nowhere")],
        ["Stäng", "Empty", "Only", "nowhere"]
    );
}

#[test]
fn values_are_filled_in_the_languages_way() {
    let language = swedish();
    assert_eq!(
        language.t("wide", &[("width", 2.44.into()), ("name", "{width}".into())]),
        "2,4 cm av {width}"
    );
    assert_eq!(
        language.t("wide", &[("width", 3_usize.into())]),
        "3 cm av {name}",
        "a value not given stays to be seen"
    );
    assert_eq!(
        language.t("says", &[("why", TextValue::Key("minutes".into(), vec![("count", 1_usize.into())]))]),
        "Läget: 1 minut"
    );
}

#[test]
fn a_number_takes_its_form() {
    let language = swedish();
    assert_eq!(language.t("minutes", &[("count", 1_usize.into())]), "1 minut");
    assert_eq!(language.t("minutes", &[("count", 5_usize.into())]), "5 minuter");
    assert_eq!(language.t("none", &[("count", 2_usize.into())]), "2 left");
    let plural_forms = |code: &str, numbers: &[u32]| {
        numbers.iter().map(|number| plural_form(code, f64::from(*number))).collect::<Vec<_>>()
    };
    assert_eq!(plural_forms("pl", &[1, 2, 5, 12, 22, 25]), ["one", "few", "many", "many", "few", "many"]);
    assert_eq!(plural_forms("ro", &[0, 1, 19, 20, 101, 102]), ["few", "one", "few", "other", "few", "few"]);
    assert_eq!(plural_forms("is", &[1, 11, 21]), ["one", "other", "one"]);
    assert_eq!(plural_forms("fr", &[0, 1, 2]), ["one", "one", "other"]);
    assert_eq!(plural_forms("ja", &[1]), ["other"]);
    assert_eq!(plural_forms("pt_BR", &[0, 1]), ["other", "one"]);
    let forms_of_one_and_a_half =
        ["en", "sv", "is", "pl", "ro", "fr", "ja"].map(|code| plural_form(code, 1.5));
    assert_eq!(forms_of_one_and_a_half, ["other", "other", "other", "other", "few", "one", "other"]);
}

#[test]
fn a_code_cannot_point_elsewhere() {
    assert!(is_code("sv") && is_code("pt-BR"));
    assert!(!is_code("") && !is_code("../sv") && !is_code("a/b") && !is_code("-"));
}

#[test]
fn a_pills_words_have_their_numbers_as_the_locale_writes_them() {
    let file = json!({ "text": { "mm": "{n} mm" } }).as_object().cloned().unwrap();
    let written_numbers = |locale: &str| {
        let language = Language::new("sv", &file, &file).with_locale(locale);
        (language.t("mm", &[("n", 2.4.into())]), language.format_number(2.0, 1))
    };
    assert_eq!(written_numbers("sv_SE"), ("2,4 mm".into(), "2,0".into()));
    assert_eq!(written_numbers("en_GB"), ("2.4 mm".into(), "2.0".into()));
    assert_eq!(written_numbers("nowhere").0, "2.4 mm");
}
