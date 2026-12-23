//! Tests the texts of a language: texts that are missing, numbers, and singular and plural forms.

use ostrobar_core::{
    Object,
    language::{Language, is_code, plural},
    problem::Say,
};
use serde_json::{Value, json};

fn file(v: Value) -> Object {
    v.as_object().cloned().unwrap_or_default()
}

fn swedish() -> Language {
    let sv = file(json!({ "locale": "sv_SE", "decimal": ",", "text": {
        "close": "Stäng", "empty": "", "wide": "{width} cm av {name}", "says": "Läget: {why}",
        "minutes": { "one": "{count} minut", "other": "{count} minuter" }, "none": {}
    } }));
    let en = file(json!({ "text": {
        "close": "Close", "empty": "Empty", "only": "Only", "none": { "one": "one left", "other": "{count} left" }
    } }));
    Language::new("sv", &sv, &en)
}

#[test]
fn what_a_language_lacks_is_in_english() {
    let t = |key| swedish().t(key, &[]);
    assert_eq!([t("close"), t("empty"), t("only"), t("nowhere")], ["Stäng", "Empty", "Only", "nowhere"]);
}

#[test]
fn values_are_filled_in_the_languages_way() {
    let l = swedish();
    assert_eq!(l.t("wide", &[("width", 2.44.into()), ("name", "{width}".into())]), "2,4 cm av {width}");
    assert_eq!(
        l.t("wide", &[("width", 3_usize.into())]),
        "3 cm av {name}",
        "a value not given stays to be seen"
    );
    assert_eq!(
        l.t("says", &[("why", Say::Key("minutes".into(), vec![("count", 1_usize.into())]))]),
        "Läget: 1 minut"
    );
}

#[test]
fn a_number_takes_its_form() {
    let l = swedish();
    assert_eq!(l.t("minutes", &[("count", 1_usize.into())]), "1 minut");
    assert_eq!(l.t("minutes", &[("count", 5_usize.into())]), "5 minuter");
    assert_eq!(l.t("none", &[("count", 2_usize.into())]), "2 left");
    let forms =
        |code: &str, numbers: &[u32]| numbers.iter().map(|n| plural(code, f64::from(*n))).collect::<Vec<_>>();
    assert_eq!(forms("pl", &[1, 2, 5, 12, 22, 25]), ["one", "few", "many", "many", "few", "many"]);
    assert_eq!(forms("ro", &[0, 1, 19, 20, 101, 102]), ["few", "one", "few", "other", "other", "few"]);
    assert_eq!(forms("is", &[1, 11, 21]), ["one", "other", "one"]);
    assert_eq!(forms("fr", &[0, 1, 2]), ["one", "one", "other"]);
    assert_eq!(forms("ja", &[1]), ["other"]);
    assert_eq!(forms("pt_BR", &[0, 1]), ["other", "one"]);
}

#[test]
fn a_code_cannot_point_elsewhere() {
    assert!(is_code("sv") && is_code("pt-BR"));
    assert!(!is_code("") && !is_code("../sv") && !is_code("a/b") && !is_code("-"));
}

#[test]
fn a_pills_words_have_their_numbers_as_the_locale_writes_them() {
    let file = json!({ "text": { "mm": "{n} mm" } }).as_object().cloned().unwrap();
    let said = |locale: &str| {
        let words = Language::new("sv", &file, &file).with_locale(locale);
        (words.t("mm", &[("n", 2.4.into())]), words.number(2.0, 1))
    };
    assert_eq!(said("sv_SE"), ("2,4 mm".into(), "2,0".into()));
    assert_eq!(said("en_GB"), ("2.4 mm".into(), "2.0".into()));
    assert_eq!(said("nowhere").0, "2.4 mm");
}
