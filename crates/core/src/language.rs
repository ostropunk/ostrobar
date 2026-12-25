//! The bar's texts in the user's language, found by key. A text that is missing is shown in English.

use crate::{
    Object,
    problem::{Problem, TextValue},
};
use pure_rust_locales::{Locale, locale_match};
use serde_json::Value as Json;
use std::{cell::RefCell, collections::HashSet};

#[derive(Debug, Clone, Default)]
pub struct Language {
    pub code: String,
    /// The locale, such as "sv_SE". It is used for dates and for the names of months and days.
    pub locale: String,
    /// The pattern for a complete date, such as "dddd d MMMM yyyy".
    pub long_date: String,
    decimal_mark: String,
    texts: Object,
    english_texts: Object,
    /// The missing keys that have been logged, so that each one is only logged once.
    logged_missing_keys: RefCell<HashSet<String>>,
}

/// Whether the code can be the name of a file in `languages/`. Only letters, `-` and `_` are allowed, so that
/// it can't point to another folder.
pub fn is_code(code: &str) -> bool {
    code.starts_with(|c: char| c.is_ascii_alphabetic())
        && code.chars().all(|c| c.is_ascii_alphabetic() || c == '-' || c == '_')
}

impl Language {
    /// Builds a language from its own file and the English one.
    pub fn new(code: &str, file: &Object, english: &Object) -> Self {
        let texts_of =
            |file: &Object| file.get("text").and_then(Json::as_object).cloned().unwrap_or_default();
        let text_or =
            |key, fallback: &str| file.get(key).and_then(Json::as_str).unwrap_or(fallback).to_owned();
        Self {
            code: code.into(),
            locale: text_or("locale", "en_GB"),
            long_date: text_or("longDate", "dddd, d MMMM yyyy"),
            decimal_mark: text_or("decimal", "."),
            texts: texts_of(file),
            english_texts: texts_of(english),
            logged_missing_keys: RefCell::default(),
        }
    }

    /// Uses the way that a locale writes numbers. This is for a pill's language files, which don't say it
    /// themselves.
    pub fn with_locale(mut self, locale: &str) -> Self {
        if let Ok(known_locale) = Locale::try_from(locale) {
            self.decimal_mark = locale_match!(known_locale => LC_NUMERIC::DECIMAL_POINT).into();
            self.locale = locale.into();
        }
        self
    }

    /// Returns the text for a key, such as `t("close", &[])`. If the text has a form for each number, the
    /// value called "count" chooses the form. If there is no text, the key itself is returned.
    pub fn t(&self, key: &str, values: &[(&str, TextValue)]) -> String {
        let has_text = |value: &&Json| match value {
            Json::String(s) => !s.is_empty(),
            Json::Object(forms) => !forms.is_empty(),
            _ => false,
        };
        let own_text = self.texts.get(key).filter(has_text).map(|value| (value, self.code.as_str()));
        let Some((text, code)) =
            own_text.or_else(|| Some((self.english_texts.get(key).filter(has_text)?, "en")))
        else {
            if self.logged_missing_keys.borrow_mut().insert(key.into()) {
                log::warn!("text: \"{key}\" isn't in languages/en.json");
            }
            return key.into();
        };
        let chosen_form = match text {
            Json::Object(forms) => {
                let count = values.iter().find_map(|(name, value)| match value {
                    TextValue::Number(n) if *name == "count" => Some(*n),
                    _ => None,
                });
                forms.get(plural_form(code, count.unwrap_or(0.0))).or_else(|| forms.get("other"))
            }
            single_text => Some(single_text),
        };
        self.fill_values(chosen_form.and_then(Json::as_str).unwrap_or(key), values)
    }

    /// Describes a problem in words.
    pub fn describe_problem(&self, problem: &Problem) -> String {
        self.t(problem.key, &problem.values)
    }

    /// Describes a problem in words, followed by the file and the line where it is.
    pub fn describe_problem_with_place(&self, problem: &Problem) -> String {
        let line = problem.line.map(|line| format!(":{line}")).unwrap_or_default();
        format!("{} ({}{line})", self.describe_problem(problem), problem.file.display())
    }

    /// Replaces each `{name}` with its value. Braces inside a value are left as they are.
    fn fill_values(&self, text: &str, values: &[(&str, TextValue)]) -> String {
        let mut filled = String::with_capacity(text.len());
        let mut remaining_text = text;
        while let Some((before, after)) = remaining_text.split_once('{') {
            filled.push_str(before);
            let value = after.split_once('}').and_then(|(name, after_name)| {
                Some((values.iter().find(|pair| pair.0 == name)?, after_name))
            });
            remaining_text = if let Some(((_, value), rest)) = value {
                filled.push_str(&self.write_value(value));
                rest
            } else {
                filled.push('{');
                after
            };
        }
        filled + remaining_text
    }

    fn write_value(&self, value: &TextValue) -> String {
        match value {
            TextValue::Text(s) => s.clone(),
            TextValue::Number(number) if number.fract() == 0.0 => format!("{number:.0}"),
            TextValue::Number(number) => self.format_number(*number, 1),
            TextValue::Key(key, values) => self.t(key, values),
        }
    }

    /// Writes a number with a fixed number of decimals and the decimal mark of the language.
    pub fn format_number(&self, number: f64, decimals: usize) -> String {
        format!("{number:.decimals$}").replace('.', &self.decimal_mark)
    }
}

/// Returns which form of a text goes with a number, by CLDR's rules. A text whose number can have
/// decimals needs the form "other" in every language.
pub fn plural_form(code: &str, count: f64) -> &'static str {
    let whole_number = count.abs().floor() as u64;
    let has_decimals = count.fract() != 0.0;
    let (last_digit, last_two_digits) = (whole_number % 10, whole_number % 100);
    match code.split(['-', '_']).next().unwrap_or_default() {
        "ja" => "other",
        "fr" if whole_number <= 1 => "one",
        "ro" if has_decimals => "few",
        _ if has_decimals => "other",
        "is" if last_digit == 1 && last_two_digits != 11 => "one",
        "fr" | "is" => "other",
        _ if whole_number == 1 => "one",
        "pl" if (2..=4).contains(&last_digit) && !(12..=14).contains(&last_two_digits) => "few",
        "pl" => "many",
        "ro" if whole_number == 0 || (1..=19).contains(&last_two_digits) => "few",
        _ => "other",
    }
}
