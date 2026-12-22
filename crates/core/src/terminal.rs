//! Questions in a terminal, for the set-up and the pills' own. Enter takes what's there; so does the end of the input.

use crate::language::Language;
use std::io::{self, BufRead, Write};

pub fn line(question: &str) -> String {
    print!("{question}");
    // (a terminal that's gone: the question can't be answered either)
    _ = io::stdout().flush();
    let mut line = String::new();
    match io::stdin().lock().read_line(&mut line) {
        Ok(0) | Err(_) => println!(),
        Ok(_) => {}
    }
    line.trim().into()
}

/// Yes or no, as the language's hint has them ("[J/n]"); "y" does for yes too. `words`: the bar's.
pub fn yes(words: &Language, question: &str, otherwise: bool) -> bool {
    yes_or_more(words, question, otherwise, || {})
}

/// The same; "?" shows more, and then it's asked again.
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

/// Which of `count` things, from 0, by the number in front of it; none: Enter.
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
