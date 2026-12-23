//! The bar's texts in the user's language, found by key. A text that is missing is shown in English.

use crate::{
    Object,
    problem::{Problem, Say},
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
    decimal: String,
    here: Object,
    english: Object,
    /// The missing keys that have been logged, so that each one is only logged once.
    missing: RefCell<HashSet<String>>,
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
        let text = |file: &Object| file.get("text").and_then(Json::as_object).cloned().unwrap_or_default();
        let word =
            |key, otherwise: &str| file.get(key).and_then(Json::as_str).unwrap_or(otherwise).to_owned();
        Self {
            code: code.into(),
            locale: word("locale", "en_GB"),
            long_date: word("longDate", "dddd, d MMMM yyyy"),
            decimal: word("decimal", "."),
            here: text(file),
            english: text(english),
            missing: RefCell::default(),
        }
    }

    /// Uses the way that a locale writes numbers. This is for a pill's language files, which don't say it
    /// themselves.
    pub fn with_locale(mut self, locale: &str) -> Self {
        if let Ok(found) = Locale::try_from(locale) {
            self.decimal = locale_match!(found => LC_NUMERIC::DECIMAL_POINT).into();
            self.locale = locale.into();
        }
        self
    }

    /// Returns the text for a key, such as `t("close", &[])`. If the text has a form for each number, the
    /// value called "count" chooses the form. If there is no text, the key itself is returned.
    pub fn t(&self, key: &str, values: &[(&str, Say)]) -> String {
        let filled = |v: &&Json| match v {
            Json::String(s) => !s.is_empty(),
            Json::Object(forms) => !forms.is_empty(),
            _ => false,
        };
        let here = self.here.get(key).filter(filled).map(|v| (v, self.code.as_str()));
        let Some((text, code)) = here.or_else(|| Some((self.english.get(key).filter(filled)?, "en"))) else {
            if self.missing.borrow_mut().insert(key.into()) {
                log::warn!("text: \"{key}\" isn't in languages/en.json");
            }
            return key.into();
        };
        let form = match text {
            Json::Object(forms) => {
                let count = values.iter().find_map(|(name, v)| match v {
                    Say::Number(n) if *name == "count" => Some(*n),
                    _ => None,
                });
                forms.get(plural(code, count.unwrap_or(0.0))).or_else(|| forms.get("other"))
            }
            whole => Some(whole),
        };
        self.fill(form.and_then(Json::as_str).unwrap_or(key), values)
    }

    /// Describes a problem in words.
    pub fn problem(&self, problem: &Problem) -> String {
        self.t(problem.key, &problem.values)
    }

    /// Describes a problem in words, followed by the file and the line where it is.
    pub fn problem_at(&self, problem: &Problem) -> String {
        let line = problem.line.map(|line| format!(":{line}")).unwrap_or_default();
        format!("{} ({}{line})", self.problem(problem), problem.file.display())
    }

    /// Replaces each `{name}` with its value. Braces inside a value are left as they are.
    fn fill(&self, text: &str, values: &[(&str, Say)]) -> String {
        let mut out = String::with_capacity(text.len());
        let mut rest = text;
        while let Some((before, after)) = rest.split_once('{') {
            out.push_str(before);
            let value = after
                .split_once('}')
                .and_then(|(name, rest)| Some((values.iter().find(|v| v.0 == name)?, rest)));
            rest = if let Some(((_, value), rest)) = value {
                out.push_str(&self.say(value));
                rest
            } else {
                out.push('{');
                after
            };
        }
        out + rest
    }

    fn say(&self, value: &Say) -> String {
        match value {
            Say::Text(s) => s.clone(),
            Say::Number(n) if n.fract() == 0.0 => format!("{n:.0}"),
            Say::Number(n) => self.number(*n, 1),
            Say::Key(key, values) => self.t(key, values),
        }
    }

    /// Writes a number with a fixed number of decimals and the decimal mark of the language.
    pub fn number(&self, number: f64, decimals: usize) -> String {
        format!("{number:.decimals$}").replace('.', &self.decimal)
    }
}

/// Returns which form of a text goes with a number, by CLDR's rules for whole numbers.
pub fn plural(code: &str, count: f64) -> &'static str {
    let n = count.abs().floor() as u64;
    let (ten, hundred) = (n % 10, n % 100);
    match code.split(['-', '_']).next().unwrap_or_default() {
        "ja" => "other",
        "fr" if n <= 1 => "one",
        "is" if ten == 1 && hundred != 11 => "one",
        "fr" | "is" => "other",
        _ if n == 1 => "one",
        "pl" if (2..=4).contains(&ten) && !(12..=14).contains(&hundred) => "few",
        "pl" => "many",
        "ro" if n == 0 || (2..=19).contains(&hundred) => "few",
        _ => "other",
    }
}
