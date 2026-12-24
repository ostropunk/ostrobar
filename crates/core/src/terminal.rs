//! Questions in a terminal, for the bar's setup and the pills' own setups. Enter chooses the suggested
//! answer, and so does the end of the input.

use crate::language::Language;
use std::io::{self, BufRead, Write};

pub fn ask_line(question: &str) -> String {
    print!("{question}");
    // If the terminal is gone, the question can't be answered either, so the error doesn't matter.
    _ = io::stdout().flush();
    let mut answer = String::new();
    match io::stdin().lock().read_line(&mut answer) {
        Ok(0) | Err(_) => println!(),
        Ok(_) => {}
    }
    answer.trim().into()
}

/// Asks a yes or no question. The letters to answer with come from the hint in the user's language, such as
/// "[J/n]", and "y" always works for yes. `bar_texts` is the bar's texts, and `default_answer` is the answer for
/// Enter.
pub fn ask_yes_or_no(bar_texts: &Language, question: &str, default_answer: bool) -> bool {
    ask_yes_or_no_with_help(bar_texts, question, default_answer, || {})
}

/// Asks like [`ask_yes_or_no`]. If the user answers "?", `show_more` is called to show more, and the question is asked
/// again.
pub fn ask_yes_or_no_with_help(
    bar_texts: &Language,
    question: &str,
    default_answer: bool,
    show_more: impl Fn(),
) -> bool {
    let hint = bar_texts.t(if default_answer { "hint_yes" } else { "hint_no" }, &[]);
    let mut letters = hint.chars().filter(|c| c.is_alphabetic()).flat_map(char::to_lowercase);
    let (yes_letter, no_letter) = (letters.next().unwrap_or('y'), letters.next().unwrap_or('n'));
    loop {
        let answer = ask_line(&format!("{question} {hint} ")).to_lowercase();
        match answer.chars().next() {
            None => return default_answer,
            Some(c) if c == no_letter => return false,
            Some(c) if c == yes_letter || c == 'y' => return true,
            Some('?' | '？') => show_more(),
            Some(_) => {}
        }
    }
}

/// Asks which of `count` things the user wants. The user answers with the number in front of it, counted from
/// 1. Returns the index counted from 0, or None for Enter.
pub fn ask_number(question: &str, count: usize) -> Option<usize> {
    loop {
        let answer = ask_line(question);
        if answer.is_empty() {
            return None;
        }
        if let Some(number) = answer
            .parse::<usize>()
            .ok()
            .and_then(|number| number.checked_sub(1))
            .filter(|index| *index < count)
        {
            return Some(number);
        }
    }
}
