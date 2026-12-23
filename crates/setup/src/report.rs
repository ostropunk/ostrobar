//! `ostrobar report`: prints what is needed to report a bug, ready to paste. It is in English, because the
//! bar's developers read it.

use crate::{
    packages::{self, Needed},
    run::Run,
};
use ostrobar_core::{programs::asked, setup::Setup};
use std::{fs, path::Path};

/// The most lines of the log to show. They are the last ones.
const LINES: usize = 40;

pub fn print(run: &mut Run) -> Result<(), String> {
    let setup = Setup::read(run.folders.clone());
    let bar = run.folders.programs.join("ostrobar").display().to_string();
    let said = |words: &[&str]| asked(words).filter(|said| !said.is_empty());
    let or = |text: String, otherwise: &str| if text.is_empty() { otherwise.to_owned() } else { text };
    let first = |words: &[&str]| said(words).and_then(|all| all.lines().next().map(str::to_owned));
    let version = |words: &[&str]| first(words).unwrap_or_else(|| "?".into());

    let kinds = run.kinds();
    let on = run.on_the_bar(&kinds.iter().map(|kind| kind.name.clone()).collect());
    let behind = kinds.iter().filter(|kind| run.now_kept(&kind.name));
    let behind: Vec<_> = behind.map(|kind| kind.name.as_str()).collect();
    let mut needed = Needed::new();
    let used = kinds.iter().filter(|kind| on.contains(&kind.name) || behind.contains(&kind.name.as_str()));
    used.for_each(|kind| run.needed_by(kind, &mut needed));
    let missing = packages::missing(needed.keys().map(String::as_str));

    let problems = said(&[&bar, "config", "problems"]).unwrap_or_else(|| {
        let read = setup.problems.iter().map(|problem| setup.language.problem_at(problem));
        ["(the bar doesn't answer)".to_owned()].into_iter().chain(read).collect::<Vec<_>>().join("\n")
    });
    let log = said(&[&bar, "log", "-p", "warning", "-n", "1000", "-o", "cat", "--no-pager"]);
    let text = format!(
        "## Versions\n- ostrobar: {} ({})\n- {}\n- GTK: {}\n- System: {}, kernel {}\n\n\
         ## Setup\n- Theme: {}, language: {}\n- Pills on the bar: {}\n- For their services alone: {}\n\n\
         ## Missing packages\n```\n{}\n```\n\n## Config problems\n```\n{problems}\n```\n\n\
         ## Log: warnings and errors (the last {LINES})\n```\n{}\n```",
        env!("CARGO_PKG_VERSION"),
        first(&["pacman", "-Q", "ostrobar"]).unwrap_or_else(|| "not from a package".into()),
        version(&["Hyprland", "--version"]),
        version(&["pkg-config", "--modversion", "gtk4"]),
        system(),
        version(&["uname", "-r"]),
        setup.theme.name,
        setup.language.code,
        or(on.into_iter().collect::<Vec<_>>().join(", "), "none"),
        or(behind.join(", "), "none"),
        or(missing.join("\n"), "none"),
        or(counted(&log.unwrap_or_default()).join("\n"), "none"),
    );
    println!("{}", private(&text, &run.home()));
    eprintln!("\n(Read it through before you post it: the log can name your files and apps.)");
    Ok(())
}

fn system() -> String {
    let about = fs::read_to_string("/etc/os-release").unwrap_or_default();
    let name = about.lines().find_map(|line| line.strip_prefix("PRETTY_NAME="));
    name.map_or_else(|| "?".into(), |name| name.trim_matches('"').into())
}

/// Returns the last lines of the log. A line that occurs several times is shown once, where it occurred last,
/// with the number of times.
fn counted(log: &str) -> Vec<String> {
    let mut all: Vec<(&str, usize)> = Vec::new();
    for line in log.lines() {
        let before = all.iter().position(|(its, _)| *its == line).map_or(0, |at| all.remove(at).1);
        all.push((line, before + 1));
    }
    let last = all.split_off(all.len().saturating_sub(LINES));
    last.into_iter().map(|(line, n)| if n > 1 { format!("{line}  (×{n})") } else { line.into() }).collect()
}

/// Replaces the home folder with ~, and removes email addresses.
fn private(text: &str, home: &Path) -> String {
    let home = home.display().to_string();
    let text = if home.len() > 1 { text.replace(&home, "~") } else { text.to_owned() };
    let is_part = |c: char| c.is_alphanumeric() || "._%+-@".contains(c);
    let is_address =
        |word: &str| word.split_once('@').is_some_and(|(who, at)| !who.is_empty() && at.contains('.'));
    // Each piece is a word and the character that ends it.
    let pieces = text.split_inclusive(|c| !is_part(c)).map(|piece| {
        let word = piece.trim_end_matches(|c| !is_part(c));
        if is_address(word) { piece.replacen(word, "<address>", 1) } else { piece.to_owned() }
    });
    pieces.collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nobody_is_named() {
        let text = "no /home/kim/x.json\nto <kim.b+a@mail.example.org>: 3@2x, user@host";
        assert_eq!(private(text, Path::new("/home/kim")), "no ~/x.json\nto <<address>>: 3@2x, user@host");
    }

    #[test]
    fn the_same_line_is_there_once() {
        assert_eq!(counted("a\nb\na"), ["b", "a  (×2)"]);
        let many: Vec<_> = (0..50).map(|n| n.to_string()).collect();
        assert_eq!(counted(&many.join("\n")), many[10..]);
    }
}
