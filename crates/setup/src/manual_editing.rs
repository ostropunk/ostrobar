//! Helps a user who doesn't have the bar's settings pill, and so has to edit the config by hand: tells them
//! where it is, and which text editor can open it.

use crate::{
    ask::Item,
    packages::{self, has_program},
    run::Run,
};

/// The text editors to look for, the simplest ones first.
const EDITORS: [&str; 8] = ["nano", "micro", "vim", "nvim", "vi", "hx", "emacs", "kak"];
/// The two editors that are offered if there is none, each with the key of the text that describes it.
const OFFERED_EDITORS: [(&str, &str); 2] =
    [("nano", "simple_ctrl_o_saves_ctrl_x"), ("vim", "powerful_but_it_has_to_be")];
const NO_EDITOR: &str = "–";

pub fn explain_manual_editing(run: &Run) {
    let path = run.short_path(&run.folders.user_config());
    let default_path = run.folders.default_config().display().to_string();
    let values = [("path", path.as_str().into()), ("home_path", default_path.into())];
    println!(
        "\n{}: {}",
        run.t_bold("your_settings_by_hand"),
        run.t("without_the_bar_has_no_settings", &values)
    );
    let show_command = |editor: &str| {
        println!("  {}", run.t("open_it_with", &[("path", format!("{editor} {path}").into())]));
    };
    let is_command_installed = |command: &String| command.split_whitespace().next().is_some_and(has_program);
    let own_editor = ["VISUAL", "EDITOR"]
        .into_iter()
        .filter_map(|variable| std::env::var(variable).ok())
        .find(is_command_installed);
    if let Some(editor) =
        own_editor.or_else(|| EDITORS.into_iter().find(|editor| has_program(editor)).map(Into::into))
    {
        return show_command(&editor);
    }
    println!("  {}", run.t("there_s_no_text_editor_here", &[]));
    let mut items: Vec<_> = OFFERED_EDITORS
        .iter()
        .map(|(name, description_key)| Item::new(name, name, &run.t(description_key, &[])))
        .collect();
    items.push(Item::new(NO_EDITOR, NO_EDITOR, &run.t("no_editor", &[])));
    let chosen = run.choose_one(&run.t("which_editor_to_install", &[]), &items, OFFERED_EDITORS[0].0);
    if chosen == NO_EDITOR {
        if let Some(command) = packages::install_command_for(&[OFFERED_EDITORS[0].0]) {
            println!("  {}", run.t("later_by_hand", &[("nano", command.join(" ").into())]));
        }
    } else if packages::install_agreed(run, &[&chosen]) {
        show_command(&chosen);
    }
}
