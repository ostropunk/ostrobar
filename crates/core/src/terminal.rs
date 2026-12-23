//! Questions in a terminal, for the bar's setup and the pills' own setups. Enter chooses the suggested
//! answer, and so does the end of the input.

use crate::language::Language;
use std::io::{self, BufRead, Write};

pub fn line(question: &str) -> String {
    print!("{question}");
    // If the terminal is gone, the question can't be answered either, so the error doesn't matter.
    _ = io::stdout().flush();
    let mut line = String::new();
    match io::stdin().lock().read_line(&mut line) {
        Ok(0) | Err(_) => println!(),
        Ok(_) => {}
    }
    line.trim().into()
}

/// Asks a yes or no question. The letters to answer with come from the hint in the user's language, such as
/// "[J/n]", and "y" always works for yes. `words` is the bar's texts, and `otherwise` is the answer for
/// Enter.
pub fn yes(words: &Language, question: &str, otherwise: bool) -> bool {
    yes_or_more(words, question, otherwise, || {})
}

/// Asks like [`yes`]. If the user answers "?", `more` is called to show more, and the question is asked
/// again.
pub fn yes_or_more(words: &Language, question: &str, otherwise: bool, more: impl Fn()) -> bool {
    let hint = words.t(if otherwise { "hint_yes" } else { "hint_no" }, &[]);
    let mut letters = hint.chars().filter(|c| c.is_alphabetic()).flat_map(char::to_lowercase);
    let (yes, no) = (letters.next().unwrap_or('y'), letters.next().unwrap_or('n'));
    loop {
        let said = line(&format!("{question} {hint} ")).to_lowercase();
        match said.chars().next() {
            None => return otherwise,
            Some(c) if c == no => return false,
            Some(c) if c == yes || c == 'y' => return true,
            Some('?' | '？') => more(),
            Some(_) => {}
        }
    }
}

/// Asks which of `count` things the user wants. The user answers with the number in front of it, counted from
/// 1. Returns the index counted from 0, or None for Enter.
pub fn number(question: &str, count: usize) -> Option<usize> {
    loop {
        let said = line(question);
        if said.is_empty() {
            return None;
        }
        if let Some(n) = said.parse::<usize>().ok().and_then(|n| n.checked_sub(1)).filter(|n| *n < count) {
            return Some(n);
        }
    }
}
