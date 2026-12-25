//! The user's `hyprland.lua`: what it starts at login, and the lines that the bar needs in it.

use crate::{
    example,
    lua::{comment_out, login_block, program_name, started_command},
    run::Run,
};
use ostrobar_compositor::binds;
use ostrobar_core::{
    folders,
    keys::{Key, Shortcut},
    loaded_settings::LoadedSettings,
};
use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
};

/// Programs that are a bar or come with one, which would be in the same place as this bar.
pub const OTHER_BARS: [&str; 12] = [
    "waybar",
    "polybar",
    "eww",
    "ags",
    "hyprpanel",
    "nwg-panel",
    "yambar",
    "ironbar",
    "sfwbar",
    "gBar",
    "tint2",
    "lemonbar",
];

pub fn config_file(run: &Run) -> PathBuf {
    run.config_folder().join("hypr/hyprland.lua")
}

/// Returns the text of the file, or an empty text if there is no file.
pub fn config_text(run: &Run) -> String {
    folders::read_file(&config_file(run)).ok().flatten().unwrap_or_default()
}

/// Whether a line starts this bar. A command that is sent to the bar, such as `ostrobar theme dark`, doesn't
/// count.
fn starts_the_bar(line: &str) -> bool {
    started_command(line).is_some_and(|command| {
        let mut command_words = command.split_whitespace().skip_while(|word| word.contains('='));
        command_words.next().is_some_and(|word| program_name(word) == "ostrobar")
            && command_words.next().is_none()
    })
}

fn starts_another_bar(line: &str) -> bool {
    started_command(line).is_some_and(|command| {
        let mut programs = command
            .split(|character: char| character.is_whitespace() || "&;|()".contains(character))
            .map(program_name);
        programs.any(|word| OTHER_BARS.iter().any(|bar| bar.eq_ignore_ascii_case(word)))
    })
}

/// Returns the lines that start another bar, each with a commented-out version. A line that holds only part
/// of a call is skipped, because the rest of the call would be left behind and break the file.
fn other_bar_changes(lua: &str) -> Vec<(String, String)> {
    let is_complete_call = |line: &&str| line.matches('(').count() == line.matches(')').count();
    let bar_lines = lua.split('\n').filter(|line| starts_another_bar(line)).filter(is_complete_call);
    bar_lines.map(|line| (line.to_owned(), comment_out(line))).collect()
}

/// Offers the lines that the bar needs: one that starts it at login, and one that loads its keys. `pills`
/// holds the names of the pills that are going to run.
pub fn offer_lines(run: &mut Run, pills: &BTreeSet<String>) -> Result<(), String> {
    let shortcuts = LoadedSettings::read(run.folders.clone()).keys.shortcuts(pills);
    example::offer_example_config(run)?;
    example::offer_settings(run, &shortcuts)?;
    let file = config_file(run);
    let Ok(lua) = std::fs::read_to_string(&file) else {
        let folder = run.short_path(&run.config_folder().join("hypr"));
        let values = [("hypr", folder.into()), ("home_target", run.start_command().into())];
        println!("\n{}", run.t("no_hyprland_config_found_in_to", &values));
        return Ok(());
    };
    let name_value = || ("name", "hyprland.lua".into());
    println!("\n{}", run.t("each_file_is_copied_first_install", &[]));

    let other_bar_lines = other_bar_changes(&lua);
    if !other_bar_lines.is_empty() {
        println!("\n{}", run.t("starts_another_bar_at_login", &[name_value()]));
        // The usual answer is "no", because the user may want another bar beside this one.
        let question = ("comment_it_out_it_s_kept", false);
        run.offer_replacements("another_bar_at_login_commented_out", &file, other_bar_lines, question)?;
    }

    if lua.lines().any(starts_the_bar) {
        println!("\n{}", run.t("starts_the_bar_at_login_already", &[name_value()]));
    } else {
        let block = login_block("ostrobar, the bar", &[&run.start_command()]);
        run.offer_addition("the_bar_at_login", &file, &block)?;
    }

    match binds::missing_load_line(&lua, &run.folders.shortcuts_file(), &run.home()) {
        None => println!("\n{}", run.t("loads_the_bar_s_binds", &[name_value()])),
        Some(line) => {
            println!(
                "\n{}: {}",
                run.t_bold("the_bar_s_hyprland_binds"),
                run.t("super_b_then_the_arrows_enter", &[])
            );
            let block = format!(
                "\n-- the bar's keys (ostrobar setup): changed in its settings, or keys.json\n{line}\n"
            );
            run.offer_addition("the_bar_s_hyprland_binds", &file, &block)?;
        }
    }
    // If the line that loads the bar's keys isn't there, a key that is freed here would do nothing at all.
    let lua = std::fs::read_to_string(&file).unwrap_or_default();
    if run.is_dry_run || binds::missing_load_line(&lua, &run.folders.shortcuts_file(), &run.home()).is_none()
    {
        free_keys(run, &file, &lua, &shortcuts)?;
    }
    Ok(())
}

/// Finds the keys that `hyprland.lua` uses and the bar wants. Asks about each of them, and comments out its
/// line if the user agrees.
fn free_keys(run: &mut Run, file: &Path, lua: &str, shortcuts: &[Shortcut]) -> Result<(), String> {
    let lines: Vec<_> = lua.split('\n').collect();
    let mut freed_binds = Vec::new();
    let user_binds = binds::file_binds(lua);
    for (shortcut, key) in
        shortcuts.iter().flat_map(|shortcut| shortcut.keys.iter().map(move |key| (shortcut, key)))
    {
        let wanted_key = Key::from_text(key);
        for bind in user_binds.iter().filter(|bind| Key::from_text(&bind.key) == wanted_key) {
            // A function of the user's own that makes the bar do something is there on purpose, so it is left
            // alone.
            if bind.command.is_none() && bind.action.contains("ostrobar") {
                continue;
            }
            let line = lines[bind.line];
            let values = [
                ("key", key.as_str().into()),
                ("line", (bind.line + 1).into()),
                ("action", shortcut.action.as_str().into()),
                ("does", bind.action.as_str().into()),
            ];
            if !is_one_bind(line) {
                println!("  {}", run.t("binds_by_hand", &values));
                continue;
            }
            let runs_same_command = bind.command.as_ref() == Some(&shortcut.command);
            let question =
                run.t(if runs_same_command { "binds_move_same" } else { "binds_move_other" }, &values);
            if run.is_dry_run {
                println!("  {question}");
            } else if run.ask_yes_no(&format!("  {question}"), runs_same_command) {
                freed_binds.push((
                    line.to_owned(),
                    format!("{} -- (the bar's now: {})", comment_out(line), shortcut.action),
                ));
            }
        }
    }
    if freed_binds.is_empty() {
        Ok(())
    } else {
        run.replace_lines("the_bar_s_hyprland_binds", file, freed_binds)
    }
}

/// Whether a line holds one complete bind and nothing else.
fn is_one_bind(line: &str) -> bool {
    line.trim_start().starts_with("hl.bind(")
        && line.matches("hl.bind(").count() == 1
        && line.matches('(').count() == line.matches(')').count()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_that_start_the_bar_are_found() {
        assert!(starts_the_bar(r#"    hl.exec_cmd("ostrobar")"#));
        assert!(starts_the_bar(
            r#"hl.on("hyprland.start", function () hl.exec_cmd('LANG=C /usr/bin/ostrobar') end)"#
        ));
        assert!(!starts_the_bar(r#"-- hl.exec_cmd("ostrobar")"#));
        assert!(!starts_the_bar(r#"hl.exec_cmd("ostrobar theme dark")"#), "a command for it");
        assert!(!starts_the_bar(r#"hl.bind("SUPER + B", hl.dsp.exec_cmd("ostrobar"))"#), "a key");
    }

    #[test]
    fn another_bar_is_commented_out() {
        let lua = "hl.on(\"hyprland.start\", function ()\n    hl.exec_cmd(\"waybar & mako\")\n    hl.exec_cmd(\"polybar main\")\n\
                   hl.exec_cmd(\"ostrobar theme dark\")\n    hl.exec_cmd(\"swaybar-tool\")\nend)\n\
                   hl.bind(\"SUPER + W\", hl.dsp.exec_cmd(\"waybar\"))\nhl.on(\"x\", function () hl.exec_cmd(\"waybar\")\nend)";
        let line_changes = other_bar_changes(lua);
        assert_eq!(line_changes.len(), 2, "{line_changes:?}");
        assert_eq!(line_changes[0].1, "    -- hl.exec_cmd(\"waybar & mako\")");
        assert_eq!(line_changes[1].1, "    -- hl.exec_cmd(\"polybar main\")");
    }
}
