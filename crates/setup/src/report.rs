//! `ostrobar report`: prints what is needed to report a bug, ready to paste. It is in English, because the
//! bar's developers read it.

use crate::{
    packages::{self, NeededPackages},
    run::Run,
};
use ostrobar_core::{loaded_settings::LoadedSettings, programs::output_of};
use std::{fs, path::Path};

/// The most lines of the log to show. They are the last ones.
const MAX_LOG_LINES: usize = 40;

pub fn print_report(run: &mut Run) -> Result<(), String> {
    let loaded_settings = LoadedSettings::read(run.folders.clone());
    let bar_program = run.folders.programs.join("ostrobar").display().to_string();
    let output_of = |command: &[&str]| output_of(command).filter(|output| !output.is_empty());
    let text_or = |text: String, fallback: &str| if text.is_empty() { fallback.to_owned() } else { text };
    let first_line_of =
        |command: &[&str]| output_of(command).and_then(|output| output.lines().next().map(str::to_owned));
    let version_of = |command: &[&str]| first_line_of(command).unwrap_or_else(|| "?".into());

    let kinds = run.available_kinds();
    let pills_on_bar = run.pills_on_the_bar(&kinds.iter().map(|kind| kind.name.clone()).collect());
    let service_kinds = kinds.iter().filter(|kind| run.is_service(&kind.name));
    let service_pills: Vec<_> = service_kinds.map(|kind| kind.name.as_str()).collect();
    let mut needed = NeededPackages::new();
    let used_kinds = kinds
        .iter()
        .filter(|kind| pills_on_bar.contains(&kind.name) || service_pills.contains(&kind.name.as_str()));
    used_kinds.for_each(|kind| run.add_needed_packages(kind, &mut needed));
    let missing = packages::missing_packages(needed.keys().map(String::as_str));

    let problems = output_of(&[&bar_program, "config", "problems"]).unwrap_or_else(|| {
        let problem_texts = loaded_settings
            .problems
            .iter()
            .map(|problem| loaded_settings.language.describe_problem_with_place(problem));
        ["(the bar doesn't answer)".to_owned()]
            .into_iter()
            .chain(problem_texts)
            .collect::<Vec<_>>()
            .join("\n")
    });
    let log = output_of(&[&bar_program, "log", "-p", "warning", "-n", "1000", "-o", "cat", "--no-pager"]);
    let text = format!(
        "## Versions\n- ostrobar: {} ({})\n- {}\n- GTK: {}\n- System: {}, kernel {}\n\n\
         ## Setup\n- Theme: {}, language: {}\n- Pills on the bar: {}\n- For their services alone: {}\n\n\
         ## Missing packages\n```\n{}\n```\n\n## Config problems\n```\n{problems}\n```\n\n\
         ## Log: warnings and errors (the last {MAX_LOG_LINES})\n```\n{}\n```",
        env!("CARGO_PKG_VERSION"),
        first_line_of(&["pacman", "-Q", "ostrobar"]).unwrap_or_else(|| "not from a package".into()),
        version_of(&["Hyprland", "--version"]),
        version_of(&["pkg-config", "--modversion", "gtk4"]),
        system_name(),
        version_of(&["uname", "-r"]),
        loaded_settings.theme.name,
        loaded_settings.language.code,
        text_or(pills_on_bar.into_iter().collect::<Vec<_>>().join(", "), "none"),
        text_or(service_pills.join(", "), "none"),
        text_or(missing.join("\n"), "none"),
        text_or(count_repeated_lines(&log.unwrap_or_default()).join("\n"), "none"),
    );
    println!("{}", remove_personal_details(&text, &run.home()));
    eprintln!("\n(Read it through before you post it: the log can name your files and apps.)");
    Ok(())
}

fn system_name() -> String {
    let os_release = fs::read_to_string("/etc/os-release").unwrap_or_default();
    let name = os_release.lines().find_map(|line| line.strip_prefix("PRETTY_NAME="));
    name.map_or_else(|| "?".into(), |name| name.trim_matches('"').into())
}

/// Returns the last lines of the log. A line that occurs several times is shown once, where it occurred last,
/// with the number of times.
fn count_repeated_lines(log: &str) -> Vec<String> {
    let mut counted_lines: Vec<(&str, usize)> = Vec::new();
    for line in log.lines() {
        let earlier_count = counted_lines
            .iter()
            .position(|(earlier_line, _)| *earlier_line == line)
            .map_or(0, |index| counted_lines.remove(index).1);
        counted_lines.push((line, earlier_count + 1));
    }
    let last_lines = counted_lines.split_off(counted_lines.len().saturating_sub(MAX_LOG_LINES));
    last_lines
        .into_iter()
        .map(|(line, count)| if count > 1 { format!("{line}  (×{count})") } else { line.into() })
        .collect()
}

/// Replaces the home folder with ~, and removes email addresses.
fn remove_personal_details(text: &str, home: &Path) -> String {
    let home_path = home.display().to_string();
    let private_text = if home_path.len() > 1 { text.replace(&home_path, "~") } else { text.to_owned() };
    let is_address_character = |character: char| character.is_alphanumeric() || "._%+-@".contains(character);
    let is_address =
        |word: &str| word.split_once('@').is_some_and(|(user, host)| !user.is_empty() && host.contains('.'));
    // Each piece is a word and the character that ends it.
    let pieces = private_text.split_inclusive(|character| !is_address_character(character)).map(|piece| {
        let word = piece.trim_end_matches(|character| !is_address_character(character));
        if is_address(word) { piece.replacen(word, "<address>", 1) } else { piece.to_owned() }
    });
    pieces.collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn personal_details_are_removed() {
        let text = "no /home/kim/x.json\nto <kim.b+a@mail.example.org>: 3@2x, user@host";
        assert_eq!(
            remove_personal_details(text, Path::new("/home/kim")),
            "no ~/x.json\nto <<address>>: 3@2x, user@host"
        );
    }

    #[test]
    fn repeated_lines_are_shown_once() {
        assert_eq!(count_repeated_lines("a\nb\na"), ["b", "a  (×2)"]);
        let numbered_lines: Vec<_> = (0..50).map(|n| n.to_string()).collect();
        assert_eq!(count_repeated_lines(&numbered_lines.join("\n")), numbered_lines[10..]);
    }
}
