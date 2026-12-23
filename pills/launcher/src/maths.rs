//! The calculator, which uses the program `qalc`.

use std::process::{Command, Stdio};

/// Returns the expression to work out. Returns None if the text doesn't look like maths, because `qalc` would
/// answer 0 for a word like "firefox".
pub fn expression(typed: &str) -> Option<&str> {
    let typed = typed.trim();
    if let Some(after) = typed.strip_prefix('=') {
        return Some(after.trim()).filter(|after| !after.is_empty());
    }
    let low = typed.to_lowercase();
    let words: Vec<&str> =
        low.split(|c: char| !c.is_alphanumeric() && c != '_').filter(|word| !word.is_empty()).collect();
    let has = |some: &[&str]| words.iter().any(|word| some.contains(word));
    if !typed.contains(|c: char| c.is_ascii_digit()) && !has(&["pi", "e", "tau"]) {
        return None;
    }
    let sign = typed.contains(|c| "-+*/^%×÷!()".contains(c));
    let word = has(&["to", "in", "sqrt", "sin", "cos", "tan", "log", "ln", "exp", "mod", "rem"]);
    // Whether the text has a number with a unit, such as "10 kg" or "5€".
    let unit = || {
        let letters: Vec<char> = typed.chars().filter(|c| !c.is_whitespace()).collect();
        letters
            .windows(2)
            .any(|two| two[0].is_ascii_digit() && (two[1].is_ascii_alphabetic() || "€$£°".contains(two[1])))
    };
    (sign || word || unit()).then_some(typed)
}

/// Returns the answer, or an empty text if there is none.
pub fn work_out(expression: &str) -> String {
    let mut command = Command::new("qalc");
    command.args(["-t", "--", expression]).stdin(Stdio::null());
    match command.output() {
        Ok(out) => answer(&String::from_utf8_lossy(&out.stdout), expression),
        Err(e) => {
            eprintln!("qalc: {e}");
            String::new()
        }
    }
}

/// Reads the answer from what `qalc` printed. If it repeats the expression, it didn't understand the words,
/// so there is no answer.
fn answer(said: &str, expression: &str) -> String {
    let last = said.trim().lines().last().unwrap_or_default().trim();
    let none = last == expression || last.to_lowercase().starts_with("error");
    if none { String::new() } else { last.into() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_looks_like_maths() {
        for maths in
            ["1 + 1", "20% of 80", "10 kg to lb", "100 USD to SEK", "5€", "2^10", "pi*2", "sqrt 9", "(3)"]
        {
            assert_eq!(expression(maths), Some(maths));
        }
        assert_eq!(expression("= 7"), Some("7"));
        for not in ["", "=", "firefox", "7", "e", "zip", "7 "] {
            assert_eq!(expression(not), None, "{not}");
        }
    }

    #[test]
    fn its_answer() {
        assert_eq!(answer("warning: x\n22,046 lb\n", "10 kg to lb"), "22,046 lb");
        assert_eq!((answer("abc\n", "abc"), answer("error: no", "1/")), (String::new(), String::new()));
    }
}
