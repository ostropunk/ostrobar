//! The calculator, which uses the program `qalc`.

use std::{
    process::{Command, Stdio},
    time::{Duration, Instant},
};

/// How long `qalc` may work on an expression. Some, such as the sum of ten million numbers, take minutes, and nothing
/// else is worked out meanwhile.
const TIME_LIMIT: Duration = Duration::from_secs(5);

/// Returns the expression to work out. Returns None if the text doesn't look like maths, because `qalc` would
/// answer 0 for a word like "firefox".
pub fn find_expression(typed_text: &str) -> Option<&str> {
    let typed_text = typed_text.trim();
    if let Some(expression) = typed_text.strip_prefix('=') {
        return Some(expression.trim()).filter(|expression| !expression.is_empty());
    }
    let lowercase = typed_text.to_lowercase();
    let words: Vec<&str> =
        lowercase.split(|c: char| !c.is_alphanumeric() && c != '_').filter(|word| !word.is_empty()).collect();
    let has_any_word = |wanted_words: &[&str]| words.iter().any(|word| wanted_words.contains(word));
    if !typed_text.contains(|c: char| c.is_ascii_digit()) && !has_any_word(&["pi", "e", "tau"]) {
        return None;
    }
    let has_sign = typed_text.contains(|c| "-+*/^%×÷!()".contains(c));
    let has_math_word =
        has_any_word(&["to", "in", "sqrt", "sin", "cos", "tan", "log", "ln", "exp", "mod", "rem"]);
    // Whether the text has a number with a unit, such as "10 kg" or "5€".
    let has_unit = || {
        let characters: Vec<char> = typed_text.chars().filter(|c| !c.is_whitespace()).collect();
        characters.windows(2).any(|pair| {
            pair[0].is_ascii_digit() && (pair[1].is_ascii_alphabetic() || "€$£°".contains(pair[1]))
        })
    };
    (has_sign || has_math_word || has_unit()).then_some(typed_text)
}

/// Returns the answer, or an empty text if there is none.
pub fn calculate(expression: &str) -> String {
    let mut command = Command::new("qalc");
    let time_limit_ms = TIME_LIMIT.as_millis().to_string();
    command.args(["-time", &time_limit_ms, "-t", "--", expression]).stdin(Stdio::null());
    let started_at = Instant::now();
    match command.output() {
        Ok(output) => read_answer(&String::from_utf8_lossy(&output.stdout), expression, started_at.elapsed()),
        Err(e) => {
            eprintln!("qalc: {e}");
            String::new()
        }
    }
}

/// Reads the answer from what `qalc` printed. If it repeats the expression, it didn't understand the words,
/// so there is no answer. If the time ran out, it printed that instead, in the user's language.
fn read_answer(output: &str, expression: &str, elapsed: Duration) -> String {
    let last_line = output.trim().lines().last().unwrap_or_default().trim();
    let is_failure =
        elapsed >= TIME_LIMIT || last_line == expression || last_line.to_lowercase().starts_with("error");
    if is_failure { String::new() } else { last_line.into() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maths_is_recognized() {
        for text in
            ["1 + 1", "20% of 80", "10 kg to lb", "100 USD to SEK", "5€", "2^10", "pi*2", "sqrt 9", "(3)"]
        {
            assert_eq!(find_expression(text), Some(text));
        }
        assert_eq!(find_expression("= 7"), Some("7"));
        for text in ["", "=", "firefox", "7", "e", "zip", "7 "] {
            assert_eq!(find_expression(text), None, "{text}");
        }
    }

    #[test]
    fn answers_are_read() {
        let soon = Duration::from_millis(50);
        assert_eq!(read_answer("warning: x\n22,046 lb\n", "10 kg to lb", soon), "22,046 lb");
        assert_eq!(read_answer("abc\n", "abc", soon), "");
        assert_eq!(read_answer("error: no", "1/", soon), "");
        assert_eq!(read_answer("avbruten\n", "9999999!", TIME_LIMIT), "", "the time ran out");
    }
}
