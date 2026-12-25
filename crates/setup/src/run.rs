//! One run of the set-up, step by step: what the user is asked, and what is done with the answers.

use crate::{
    accessibility::{self, AidChoices},
    apps,
    ask::{Asker, Item},
    changes::{self, Change, ChangeKind, Changes, UndoResult},
    diff, hyprland, login,
    lua::LineChange,
    mac, manual_editing, other_bars,
    packages::{self, NeededPackages, has_program},
    plugins, screens, session, summary, system,
    wide::cut_to_width,
};
use ostrobar_core::{
    Object,
    catalogue::{self, AvailablePill},
    config::{self, Config, ConfigTexts},
    edit, entries,
    folders::{self, Folders},
    home_folder, pills,
    problem::TextValue,
    rows::{self, PillNames},
};
use serde_json::{Value as Json, json};
use std::{
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

/// The most columns that a pill's description may take in a list.
const MAX_DESCRIPTION_COLUMNS: usize = 78;
/// The name of the settings pill, where everything that is chosen here can be changed later.
const SETTINGS_PILL: &str = "settings";

pub struct Run {
    pub folders: Folders,
    /// Whether this is a dry run, which only shows what would be done and changes nothing.
    pub is_dry_run: bool,
    asker: Asker,
    changes: Changes,
    /// The text of the user's config. `config` below is the same text after it has been read, together with
    /// the defaults.
    config_text: String,
    config: Config,
}

impl Run {
    pub fn new(folders: Folders, is_dry_run: bool) -> Self {
        let mut run = Self {
            asker: Asker::new(&folders, "en"),
            changes: Changes::new(&folders.state),
            config_text: String::new(),
            config: Config::new(&folders.default_config(), &folders.user_config()),
            folders,
            is_dry_run,
        };
        let user_text = folders::read_file(&run.folders.user_config()).ok().flatten().unwrap_or_default();
        run.set_config_text(user_text);
        let language = run.starting_language();
        run.asker.set_language(&language);
        run
    }

    /// Returns the language of the user's config if it has one, otherwise the system's. It is English if the
    /// bar doesn't have that language.
    fn starting_language(&self) -> String {
        let own_language =
            self.config.user_settings().get("language").and_then(Json::as_str).map(ToOwned::to_owned);
        let system_languages =
            ["LC_ALL", "LC_MESSAGES", "LANG"].into_iter().filter_map(|name| std::env::var(name).ok());
        let system_locale = system_languages.into_iter().find(|value| !value.is_empty()).unwrap_or_default();
        let system_language = system_locale.split(['_', '.', '@']).next().unwrap_or_default().to_owned();
        let available = self.folders.language_codes();
        own_language
            .into_iter()
            .chain([system_language])
            .find(|code| available.contains(code))
            .unwrap_or_else(|| "en".into())
    }

    fn set_config_text(&mut self, text: String) {
        self.config = self.parse_config(&text);
        self.config_text = text;
    }

    // ── for the steps ──

    /// Returns the text of the default config.
    pub fn default_config_text(&self) -> String {
        folders::read_file(&self.folders.default_config()).ok().flatten().unwrap_or_default()
    }

    pub fn t(&self, key: &str, values: &[(&str, TextValue)]) -> String {
        self.asker.t(key, values)
    }

    pub fn t_bold(&self, key: &str) -> String {
        self.asker.bold(&self.t(key, &[]))
    }

    pub fn ask_yes_no(&self, question: &str, default_answer: bool) -> bool {
        self.asker.ask_yes_no(question, default_answer)
    }

    /// Asks a question before something is changed. In a dry run it isn't asked: the user is told that
    /// nothing is written, and the answer is "no".
    pub fn confirm_change(&self, question: &str, default_answer: bool) -> bool {
        if self.is_dry_run {
            println!("{}", self.t("dry_run_not_written", &[]));
        }
        !self.is_dry_run && self.ask_yes_no(question, default_answer)
    }

    /// Runs a program, which may ask the user something itself. Returns whether it succeeded. In a dry run
    /// the command is only shown.
    pub fn run_command(&self, words: &[&str]) -> bool {
        println!("  $ {}", words.join(" "));
        self.is_dry_run
            || Command::new(words[0]).args(&words[1..]).status().is_ok_and(|status| status.success())
    }

    /// Starts a program now, the same way as at login. Does nothing outside Hyprland.
    pub fn start_in_hyprland(&self, command: &str) {
        if is_in_hyprland() {
            let quoted = Json::from(command);
            self.run_command(&["hyprctl", "dispatch", &format!("hl.dsp.exec_cmd({quoted})")]);
        }
    }

    pub fn home(&self) -> PathBuf {
        std::env::home_dir().unwrap_or_default()
    }

    /// Returns the folder where all programs keep their configs, usually `~/.config`.
    pub fn config_folder(&self) -> PathBuf {
        self.folders.all_configs_folder().into()
    }

    /// Returns a path with ~ for the home folder, such as "~/.config/…".
    pub fn short_path(&self, path: &Path) -> String {
        home_folder::shorten(path, &self.home())
    }

    /// Returns the command that starts the bar. It is only the name if the bar is installed, otherwise the
    /// whole path.
    pub fn start_command(&self) -> String {
        let name = "ostrobar";
        if has_program(name) { name.into() } else { self.folders.programs.join(name).display().to_string() }
    }

    pub fn choose_many(&self, question: &str, items: &[Item], chosen: PillNames) -> PillNames {
        self.asker.choose_many(question, items, chosen)
    }

    pub fn choose_one(&self, question: &str, items: &[Item], current_key: &str) -> String {
        self.asker.choose_one(question, items, current_key)
    }

    pub fn ask_for_text(&self, question: &str) -> String {
        self.asker.ask_for_text(question)
    }

    pub fn bold_text(&self, text: &str) -> String {
        self.asker.bold(text)
    }

    /// Shows a line that is going to be written.
    pub fn show_added_line(&self, line: &str) {
        println!("  {}", self.asker.bold(&format!("+ {line}")));
    }

    /// Returns an object from the user's own config, without the defaults. It is empty if the config doesn't
    /// have it.
    pub fn own_object(&self, key: &str) -> Object {
        self.config.user_settings().get(key).and_then(Json::as_object).cloned().unwrap_or_default()
    }

    pub fn default_object(&self, key: &str) -> Object {
        self.config.default_value(key).and_then(Json::as_object).cloned().unwrap_or_default()
    }

    /// Whether an app follows the bar's theme. An app that the config doesn't name does.
    pub fn is_app_themed(&self, app: &str) -> bool {
        apps::is_app_themed(&self.config, app)
    }

    /// Shows lines and offers to add them at the end of a file. Returns whether they were added.
    pub fn offer_addition(&mut self, title_key: &str, file: &Path, block: &str) -> Result<bool, String> {
        println!("\n{}", self.t("this_goes_at_the_end_of", &[("conf", self.short_path(file).into())]));
        for line in block.trim_matches('\n').lines() {
            self.show_added_line(line);
        }
        if !self.confirm_change(&self.t("add_it", &[]), true) {
            return Ok(false);
        }
        self.add_to_file(&self.t(title_key, &[]), file, block).map(|()| true)
    }

    /// Shows lines with their replacements and offers to replace them. `question_and_default` is the key of the
    /// question's text, and the answer that Enter gives.
    pub fn offer_replacements(
        &mut self,
        title_key: &str,
        file: &Path,
        lines: Vec<LineChange>,
        question_and_default: (&str, bool),
    ) -> Result<(), String> {
        for (before, after) in &lines {
            println!("  - {before}\n  + {after}");
        }
        if lines.is_empty()
            || !self.confirm_change(&self.t(question_and_default.0, &[]), question_and_default.1)
        {
            return Ok(());
        }
        self.replace_lines(title_key, file, lines)
    }

    /// Changes one of the desktop's settings. If that fails, the user is told and the run continues.
    pub fn set_desktop_setting(&mut self, title_key: &str, schema: &str, key: &str, value: &str) {
        let name = self.t(title_key, &[]);
        if self.changes.set_desktop_setting(&name, schema, key, value).is_err() {
            println!("  {}", self.t("gsettings_couldn_t_set", &[("key", format!("{schema} {key}").into())]));
        }
    }

    /// Returns the current value of one of the bar's settings.
    pub fn text_setting(&self, key: &str) -> &str {
        self.config.text_setting(key)
    }

    pub fn is_on(&self, key: &str) -> bool {
        self.config.is_on(key)
    }

    pub fn add_to_file(&mut self, title: &str, file: &Path, block: &str) -> Result<(), String> {
        self.changes.append(title, file, block).map_err(|e| format!("{}: {e}", file.display()))?;
        println!("  {title}: {}", self.t("added_to", &[("conf", self.short_path(file).into())]));
        self.reload_hyprland_config(file);
        Ok(())
    }

    /// Makes a file that doesn't exist yet.
    pub fn make_file(&mut self, title: &str, file: &Path, text: &str) -> Result<(), String> {
        self.changes.write_file(title, file, text).map_err(|e| format!("{}: {e}", file.display()))?;
        println!("  {title}: {}", self.t("made", &[("path", self.short_path(file).into())]));
        Ok(())
    }

    pub fn replace_lines(
        &mut self,
        title_key: &str,
        file: &Path,
        lines: Vec<(String, String)>,
    ) -> Result<(), String> {
        let title = self.t(title_key, &[]);
        self.changes.replace_lines(&title, file, lines).map_err(|e| e.to_string())?;
        println!("  {title}: {}", self.t("changed_in", &[("conf", self.short_path(file).into())]));
        self.reload_hyprland_config(file);
        Ok(())
    }

    /// Makes Hyprland read its config again. It does this by itself when the file changes, but not always
    /// when the file has been replaced by a new one with the same name.
    fn reload_hyprland_config(&self, file: &Path) {
        if file == hyprland::config_file(self) && is_in_hyprland() {
            _ = Command::new("hyprctl").arg("reload").stdout(Stdio::null()).stderr(Stdio::null()).status();
        }
    }

    // ── the steps ──

    pub fn run_all_steps(&mut self) -> Result<(), String> {
        println!("{}", self.t_bold("ostrobar_s_install_helper"));
        if self.is_dry_run {
            println!("{}", self.t("dry_run_nothing_is_changed", &[]));
        }
        println!("{}", self.t("enter_keeps_what_s_there_nothing", &[]));
        if !packages::has_package_manager() {
            println!("{}", self.t("this_isn_t_arch_linux_the", &[]));
        }
        if !self.check_or_repair_config()? {
            return Ok(());
        }
        let mut new_text = self.text_to_edit();

        let language = self.choose_language();
        self.asker.set_language(&language);
        let access = accessibility::ask_for_aids(self);
        let kinds = self.available_kinds();
        let known_pills: PillNames = kinds.iter().map(|kind| kind.name.clone()).collect();

        self.print_heading(1, "the_pills_on_the_bar");
        let chosen_pills = self.choose_pills(&kinds, &known_pills);
        let service_pills = self.choose_services(&kinds, &chosen_pills);
        let running_kinds: Vec<&AvailablePill> = kinds
            .iter()
            .filter(|kind| chosen_pills.contains(&kind.name) || service_pills.contains(&kind.name))
            .collect();
        new_text = self.with_chosen_extras(&new_text, &running_kinds)?;
        new_text = self.with_pills(&new_text, &chosen_pills, &service_pills, &known_pills)?;

        self.print_heading(2, "the_apps_that_follow_the_theme");
        let mut themed_apps = apps::choose_apps(self);
        let theme_app_changes = apps::setting_changes(self, &themed_apps);
        if !theme_app_changes.is_empty() {
            new_text = edited_or_error(edit::change_object(&new_text, "themeApps", &theme_app_changes))?;
        }
        println!("\n{}", self.t_bold("the_theme"));
        new_text = self.with_chosen_theme_and_keys(&new_text, &language, &access)?;

        let config_path = self.short_path(&self.folders.user_config());
        self.asker.print_heading(3, &self.t("your_config", &[("config_path", config_path.into())]));
        self.confirm_and_write_config(&new_text)?;

        self.print_heading(4, "packages");
        let mut needed = NeededPackages::new();
        running_kinds.iter().for_each(|kind| self.add_needed_packages(kind, &mut needed));
        for package in self.asker.language_packages(&language) {
            let reason = self.t("language", &[("who", self.asker.language_name(&language).into())]);
            needed.entry(package).or_default().push(reason);
        }
        apps::add_needed_packages(self, &themed_apps, &mut needed);
        access.add_needed_packages(self, &mut needed);
        packages::install_packages(self, needed);
        let running_pills: PillNames = running_kinds.iter().map(|kind| kind.name.clone()).collect();
        self.offer_pill_set_ups(&running_pills)?;

        self.print_heading(5, "hyprland_s_config");
        hyprland::offer_lines(self, &running_pills)?;
        screens::choose_screens(self)?;
        let is_package_needed = |package: &str| {
            running_kinds
                .iter()
                .any(|kind| kind.needed_packages.iter().any(|needed_package| needed_package == package))
        };
        if is_package_needed(session::CLIPBOARD) {
            session::set_up_clipboard(self)?;
        }
        session::set_up_input_method(self)?;
        mac::offer_top_row_change(self);
        accessibility::set_up_aids(self, &access)?;
        plugins::offer_lens(self, false)?;
        plugins::offer_capture(self, false)?;

        self.print_heading(6, "apps_in_the_theme");
        // If the user didn't let the config be written, what the config says is used, not what was chosen.
        if !self.is_dry_run {
            themed_apps.retain(|app| self.is_app_themed(app));
        }
        apps::connect_apps(self, &themed_apps, is_package_needed(apps::LOCK_SCREEN))?;
        if running_pills.iter().any(|pill| takes_bus_name(&self.folders, pill, session::NOTIFICATIONS_NAME)) {
            session::offer_to_stop_other_notifier(self);
        }
        let has_other_bar = other_bars::offer_to_stop_other_bars(self);

        self.print_heading(7, "setup.at_login");
        self.offer_to_start_bar(has_other_bar);
        login::set_up_hyprland_start(self, access.has_aid(accessibility::SCREEN_READER))?;
        if !chosen_pills.contains(SETTINGS_PILL) {
            manual_editing::explain_manual_editing(self);
        }
        accessibility::show_first_keys(self, &access);
        Ok(())
    }

    /// Sets up only the accessibility aids.
    pub fn set_up_access(&mut self) -> Result<(), String> {
        if !self.check_or_repair_config()? {
            return Ok(());
        }
        let access = accessibility::ask_for_aids(self);
        let theme_setting = ("theme", json!(access.suggested_theme(self.config.text_setting("theme"))));
        let new_text = self.with_settings(
            &self.text_to_edit(),
            access.bar_settings(self).into_iter().chain([theme_setting]),
        )?;
        self.confirm_and_write_config(&new_text)?;
        let mut needed = NeededPackages::new();
        access.add_needed_packages(self, &mut needed);
        packages::install_packages(self, needed);
        accessibility::set_up_aids(self, &access)?;
        accessibility::show_first_keys(self, &access);
        Ok(())
    }

    /// Prints which of the parts that have a run of their own are set up, as JSON for the settings (⚙).
    pub fn print_status(&mut self) -> Result<(), String> {
        let mut report = json!({ "accessibility": accessibility::aid_states(self) });
        for (plugin, is_loaded) in plugins::loaded_plugins() {
            report[plugin] = is_loaded;
        }
        println!("{report}");
        Ok(())
    }

    /// Returns every pill that can be chosen.
    pub fn available_kinds(&self) -> Vec<AvailablePill> {
        catalogue::all_pills(&self.folders, &self.asker.language.code)
    }

    /// Adds the packages that a pill needs to `needed`. If the pill comes in a package that isn't installed,
    /// that is the only one, because it brings the others.
    pub fn add_needed_packages(&self, kind: &AvailablePill, needed: &mut NeededPackages) {
        let packages = kind.package.as_ref().map_or(&kind.needed_packages[..], std::slice::from_ref);
        for package in packages {
            let reason = self.t("pill", &[("who", kind.title.as_str().into())]);
            needed.entry(package.clone()).or_default().push(reason);
        }
    }

    /// Offers what each pill has to set up itself. The list of pills is read again, because a pill that was
    /// installed just now has only now got its set-up script.
    pub fn offer_pill_set_ups(&mut self, pills: &PillNames) -> Result<(), String> {
        for kind in self.available_kinds().iter().filter(|kind| pills.contains(&kind.name)) {
            kind.system_script.iter().for_each(|system| system::offer_system_change(self, system));
            if kind.has_setup {
                crate::pills::offer_pill_set_up(self, kind)?;
            }
        }
        Ok(())
    }

    pub fn print_heading(&self, number: usize, key: &str) {
        self.asker.print_heading(number, &self.t(key, &[]));
    }

    /// Returns the pills that are on the bar, including those on the bars of particular screens.
    pub fn pills_on_the_bar(&self, known_pills: &PillNames) -> PillNames {
        let layouts =
            ["bar", "monitors"].into_iter().filter_map(|setting| self.config.all_settings().get(setting));
        layouts.flat_map(|layout| rows::known_names_in(layout, known_pills)).collect()
    }

    /// Whether the pill is already kept for the services it gives.
    pub fn is_service(&self, pill: &str) -> bool {
        self.config.services().iter().any(|service| service.name == pill)
    }

    /// Returns a pill's current settings. If the pill is there several times, they are the settings of the
    /// first one.
    pub fn pill_settings(&self, pill: &str) -> Object {
        let description = pills::read_pill_config(&self.folders, pill);
        let mut settings = description.get("settings").and_then(Json::as_object).cloned().unwrap_or_default();
        let mut settings_by_pill = summary::settings_by_pill(&self.config);
        settings.extend(
            settings_by_pill
                .remove(pill)
                .and_then(|instances| instances.into_values().next())
                .unwrap_or_default(),
        );
        settings
    }

    /// Reads another text as if it were the user's config, with the same defaults.
    pub fn parse_config(&self, text: &str) -> Config {
        let mut config = Config::new(&self.folders.default_config(), &self.folders.user_config());
        config.read(ConfigTexts { defaults: &self.default_config_text(), user: text, last_good: "" });
        config
    }

    /// The config, after it has been read.
    pub fn config(&self) -> &Config {
        &self.config
    }

    /// Returns a language's name in that language.
    pub fn language_name(&self, code: &str) -> String {
        self.asker.language_name(code)
    }

    /// Returns the code of the language that this run uses.
    pub fn language_code(&self) -> &str {
        &self.asker.language.code
    }

    /// Returns the config in effect, including the defaults.
    pub fn effective_config(&self) -> &Object {
        self.config.all_settings()
    }

    /// Returns the text of the user's config to make changes in, or the text of a new config if there is
    /// none.
    pub fn text_to_edit(&self) -> String {
        if self.config_text.trim().is_empty() {
            edit::NEW_CONFIG_TEXT.to_owned()
        } else {
            self.config_text.clone()
        }
    }

    /// Returns the config `text` with these settings, leaving out those that already have that value.
    fn with_settings<'a>(
        &self,
        text: &str,
        settings: impl IntoIterator<Item = (&'a str, Json)>,
    ) -> Result<String, String> {
        settings
            .into_iter()
            .filter(|(key, value)| self.config.all_settings().get(*key) != Some(value))
            .try_fold(text.to_owned(), |edited_text, (key, value)| {
                edited_or_error(edit::set_value(&edited_text, key, Some(&value)))
            })
    }

    /// Checks that the user's config can be read. If it can't, the user can go back to the last version that
    /// worked, start again from the defaults, or stop and correct it. Returns false if the config still can't
    /// be read as it is, so that the run has to stop.
    pub fn check_or_repair_config(&mut self) -> Result<bool, String> {
        let Err(mistake) = config::read_object(&self.config_text) else { return Ok(true) };
        if self.config_text.trim().is_empty() {
            return Ok(true);
        }
        let line = ("line", mistake.line.into());
        let place_key = if mistake.is_comma_missing { "a_comma_missing_at_the_end" } else { "line" };
        let place = self.t(place_key, &[line]);
        let path = self.short_path(&self.folders.user_config());
        println!("\n{} ({path}): {place}", self.t_bold("your_config_can_t_be_read"));
        let last_good_text = folders::read_file(&self.folders.last_good_config()).ok().flatten();
        let last_good_text = last_good_text.filter(|text| config::read_object(text).is_ok());
        let restore_choice = last_good_text.as_ref().map(|_| ("restore", "go_back_to_the_last_version"));
        let choices = restore_choice
            .into_iter()
            .chain([("defaults", "start_over_from_the_defaults_an"), ("stop", "stop_here_and_fix_it_by")]);
        let items: Vec<_> =
            choices.map(|(choice, text_key)| Item::new(choice, &self.t(text_key, &[]), "")).collect();
        let new_text = match self.asker.choose_one("", &items, "stop").as_str() {
            "restore" => last_good_text.unwrap_or_default(),
            "defaults" => edit::NEW_CONFIG_TEXT.into(),
            _ => {
                println!("{}", self.t("left_as_it_is_the_mistake", &[("where", place.into())]));
                return Ok(false);
            }
        };
        println!("{}", self.t("your_file_is_backed_up_before", &[]));
        self.confirm_and_write_config(&new_text)?;
        // A dry run doesn't write the config, but the questions that follow are asked as if it had.
        if self.is_dry_run {
            self.set_config_text(new_text.clone());
        }
        Ok(self.config_text == new_text)
    }

    fn choose_language(&self) -> String {
        let codes: Vec<_> = self.folders.language_codes();
        let items: Vec<_> =
            codes.iter().map(|code| Item::new(code, &self.asker.language_name(code), "")).collect();
        println!("\n{}", self.t_bold("the_language"));
        self.asker.choose_one(&format!("{}:", self.t("the_language", &[])), &items, &self.starting_language())
    }

    fn choose_pills(&self, kinds: &[AvailablePill], known_pills: &PillNames) -> PillNames {
        let has_own_bar = self.config.user_settings().contains_key("bar")
            || self.config.user_settings().contains_key("monitors");
        println!(
            "{}\n",
            self.t(
                if has_own_bar { "chosen_the_ones_on_your_bar" } else { "chosen_the_default_bar_taken_off" },
                &[]
            )
        );
        let items: Vec<_> = kinds
            .iter()
            .map(|kind| {
                Item::new(&kind.name, &kind.title, &cut_to_width(&kind.description, MAX_DESCRIPTION_COLUMNS))
            })
            .collect();
        self.asker.choose_many(
            &format!("{}.", self.t("the_pills_on_the_bar", &[])),
            &items,
            self.pills_on_the_bar(known_pills),
        )
    }

    /// Asks which of the pills that aren't on the bar should run anyway, for the services they give without
    /// it.
    fn choose_services(&self, kinds: &[AvailablePill], chosen_pills: &PillNames) -> PillNames {
        let offered_kinds = kinds.iter().filter(|kind| !chosen_pills.contains(&kind.name));
        let offered_items: Vec<_> = offered_kinds
            .filter_map(|kind| Some(Item::new(&kind.name, &kind.title, kind.service_text.as_ref()?)))
            .collect();
        if offered_items.is_empty() {
            return PillNames::new();
        }
        println!(
            "\n{}\n{}\n",
            self.t_bold("background_services_only"),
            self.t("a_pill_is_also_what_it", &[])
        );
        let current_services = self
            .config
            .services()
            .into_iter()
            .map(|pill| pill.name)
            .filter(|name| offered_items.iter().any(|item| item.key == *name))
            .collect();
        self.asker.choose_many(&self.t("which_pills_do_you_add_as", &[]), &offered_items, current_services)
    }

    /// Asks what the pills should give each other. The items that are on are chosen at first, or all of them
    /// if the config doesn't have "extras".
    fn with_chosen_extras(&self, text: &str, kinds: &[&AvailablePill]) -> Result<String, String> {
        let extras = kinds.iter().flat_map(|kind| {
            kind.extras.iter().map(move |(id, description)| Item::new(id, &kind.title, description))
        });
        let items: Vec<_> = extras.collect();
        if items.is_empty() {
            return Ok(text.into());
        }
        println!("\n{}\n{}\n", self.t_bold("extras"), self.t("pills_can_also_work_together_the", &[]));
        let own_extras = self.config.user_settings().get("extras").and_then(Json::as_object);
        let is_on =
            |id: &str| own_extras.is_none_or(|own_extras| own_extras.get(id) == Some(&Json::Bool(true)));
        let current_extras =
            items.iter().filter(|item| is_on(&item.key)).map(|item| item.key.clone()).collect();
        let chosen =
            self.asker.choose_many(&self.t("which_extras_do_you_turn_on", &[]), &items, current_extras);
        if own_extras.is_none() && chosen.is_empty() {
            return edited_or_error(edit::set_value(text, "extras", Some(&json!({}))));
        }
        let is_changed =
            |item: &&Item| own_extras.is_none() || chosen.contains(&item.key) != is_on(&item.key);
        let new_value = |item: &Item| if chosen.contains(&item.key) { Json::Bool(true) } else { Json::Null };
        let changes: Object =
            items.iter().filter(is_changed).map(|item| (item.key.clone(), new_value(item))).collect();
        let new_text = edited_or_error(edit::change_object(text, "extras", &changes))?;
        // If the last item is removed, "extras" disappears with it, and the next run would suggest all of
        // them again. An empty object prevents that.
        let has_extras = config::read_object(&new_text).is_ok_and(|config| config.contains_key("extras"));
        if has_extras {
            Ok(new_text)
        } else {
            edited_or_error(edit::set_value(&new_text, "extras", Some(&json!({}))))
        }
    }

    fn with_pills(
        &self,
        text: &str,
        chosen_pills: &PillNames,
        service_pills: &PillNames,
        known_pills: &PillNames,
    ) -> Result<String, String> {
        let mut new_text = text.to_owned();
        let object_or_empty =
            |value: Option<&Json>| value.and_then(Json::as_object).cloned().unwrap_or_default();
        let (current_bar, default_bar) = (
            object_or_empty(self.config.all_settings().get("bar")),
            object_or_empty(self.config.default_value("bar")),
        );
        // A pill that is only on the bar of a particular screen has its place already, so it isn't added to
        // the bar of the other screens.
        let screen_bars = object_or_empty(self.config.all_settings().get("monitors"));
        let current_pills = rows::known_names_in(&Json::Object(current_bar.clone()), known_pills);
        let pills_on_screen_bars = rows::known_names_in(&Json::Object(screen_bars.clone()), known_pills);
        let on_the_bar: PillNames = chosen_pills
            .iter()
            .filter(|name| current_pills.contains(*name) || !pills_on_screen_bars.contains(*name))
            .cloned()
            .collect();
        // If the user's config has no bar, there is nothing of the user's to keep in it, so the bar is made
        // of the chosen pills only.
        let bar_to_change =
            if self.config.user_settings().contains_key("bar") { current_bar.clone() } else { Object::new() };
        let mut bar =
            Json::Object(rows::rows_with_pills(&bar_to_change, &default_bar, &on_the_bar, known_pills));
        for kind in self.available_kinds().iter().filter(|kind| on_the_bar.contains(&kind.name)) {
            if let Some(key) = &kind.id_setting {
                bar = entries::with_ids(&bar, self.config.all_settings(), &kind.name, key);
            }
        }
        let bar = object_or_empty(Some(&bar));
        if bar != current_bar {
            new_text = edited_or_error(edit::set_rows(&new_text, "bar", &bar))?;
        }
        let remaining_screen_bars = rows::rows_with_only(&screen_bars, chosen_pills, known_pills);
        if remaining_screen_bars != screen_bars {
            new_text = edited_or_error(edit::set_rows(&new_text, "monitors", &remaining_screen_bars))?;
        }
        // The entries that stay keep their settings.
        let entry_name = |entry: &Json| match entry {
            Json::String(name) => name.clone(),
            _ => entry
                .as_object()
                .and_then(|entry_object| entry_object.keys().next().cloned())
                .unwrap_or_default(),
        };
        let current_services =
            self.config.all_settings().get("services").and_then(Json::as_array).cloned().unwrap_or_default();
        let mut new_services: Vec<_> = current_services
            .iter()
            .filter(|entry| service_pills.contains(&entry_name(entry)))
            .cloned()
            .collect();
        let added_services = service_pills
            .iter()
            .filter(|name| !current_services.iter().any(|entry| entry_name(entry) == **name));
        new_services.extend(added_services.map(|name| json!(name)));
        if new_services != current_services {
            new_text =
                edited_or_error(edit::set_value(&new_text, "services", Some(&Json::Array(new_services))))?;
        }
        Ok(new_text)
    }

    fn with_chosen_theme_and_keys(
        &self,
        text: &str,
        language: &str,
        aid_choices: &AidChoices,
    ) -> Result<String, String> {
        let themes: Vec<_> =
            self.folders.theme_names().iter().map(|name| Item::new(name, name, "")).collect();
        let theme = self.asker.choose_one(
            &format!("{}:", self.t("the_theme", &[])),
            &themes,
            &aid_choices.suggested_theme(self.config.text_setting("theme")),
        );
        println!("\n{}: {}", self.t_bold("the_cards"), self.t("a_pill_s_card_opens_on", &[]));
        let opens_on_hover =
            self.ask_yes_no(&self.t("open_the_cards_on_hover_as", &[]), self.config.is_on("hoverPeek"));
        println!(
            "\n{}: {}",
            self.t_bold("the_keyboard_on_the_bar"),
            self.t("super_b_then_the_arrows_enter", &[])
        );
        let uses_vim_keys = self.ask_yes_no(&self.t("h_j_k_l_as_the", &[]), self.config.is_on("keyboardVim"));
        let chosen_settings = [
            ("theme", json!(theme)),
            ("hoverPeek", json!(opens_on_hover)),
            ("keyboardVim", json!(uses_vim_keys)),
        ];
        let new_text =
            self.with_settings(text, chosen_settings.into_iter().chain(aid_choices.bar_settings(self)))?;
        // A language that differs from the system's is written even if it is the default. Otherwise the next
        // run would suggest the system's language.
        if self.starting_language() == language && self.config.text_setting("language") == language {
            return Ok(new_text);
        }
        edited_or_error(edit::set_value(&new_text, "language", Some(&json!(language))))
    }

    /// Shows what changes in the config, and writes it if the user agrees.
    pub fn confirm_and_write_config(&mut self, new_text: &str) -> Result<(), String> {
        let path = self.folders.user_config();
        let is_there = path.exists();
        if new_text == self.config_text || !is_there && new_text == edit::NEW_CONFIG_TEXT {
            println!("{}", self.t("your_config_nothing_to_change", &[]));
            return Ok(());
        }
        let show_changed_lines = || {
            println!("\n{}", self.t("lines_in_the_file", &[]));
            for line in diff::changed_lines(&self.config_text, new_text) {
                println!("  {}", self.asker.bold(&line));
            }
        };
        let descriptions = summary::describe_changes(self, &self.config_text, new_text);
        descriptions.iter().for_each(|line| println!("  • {line}"));
        // Some changes can't be described in words, such as a changed comment, or any change to a config with
        // a mistake in it. Then the changed lines are shown.
        if descriptions.is_empty() || self.is_dry_run {
            show_changed_lines();
        }
        let short_path = self.short_path(&path);
        if self.is_dry_run {
            println!("{}", self.t("dry_run_not_saved", &[]));
            return Ok(());
        }
        let make_question = self.t("make_your_config", &[("path", short_path.as_str().into())]);
        let question = if is_there { self.t("update_your_config", &[]) } else { make_question };
        if !self.asker.ask_yes_no_with_help(&format!("\n{question}"), true, show_changed_lines) {
            println!("{}", self.t("left_as_it_was", &[]));
            return Ok(());
        }
        // If the bar or the user has written to the file in the meantime, that isn't overwritten.
        if folders::read_file(&path).ok().flatten().unwrap_or_default() != self.config_text {
            return Err(format!("{short_path}: it has changed meanwhile"));
        }
        let title = self.t("your_config", &[("config_path", short_path.as_str().into())]);
        let backup =
            self.changes.write_file(&title, &path, new_text).map_err(|e| format!("{short_path}: {e}"))?;
        println!(
            "{}",
            match backup {
                Some(backup) => {
                    let short_backup = self.short_path(&backup);
                    self.t(
                        "updated_a_copy_from_before_is",
                        &[("path", short_path.into()), ("backup", short_backup.into())],
                    )
                }
                None => self.t("made", &[("path", short_path.into())]),
            }
        );
        self.set_config_text(new_text.into());
        Ok(())
    }

    /// Offers to start the bar now. `has_other_bar` is whether another bar is running in its place, and then the
    /// usual answer is "no".
    fn offer_to_start_bar(&self, has_other_bar: bool) {
        let program = self.folders.programs.join("ostrobar");
        let status =
            Command::new(program).args(["bar", "pills"]).stdout(Stdio::null()).stderr(Stdio::null()).status();
        if status.is_ok_and(|status| status.success()) {
            println!("\n{}", self.t("the_bar_is_running_it_follows", &[]));
            return;
        }
        let command = self.start_command();
        // Outside Hyprland the bar can't be started. How to get into Hyprland is explained in the next step.
        if !is_in_hyprland() {
            return;
        }
        if !self.is_dry_run
            && self.ask_yes_no(&format!("\n{}", self.t("start_the_bar_now", &[])), !has_other_bar)
        {
            self.start_in_hyprland(&command);
        } else {
            println!("\n{}", self.t("start_it_with", &[("target", command.into())]));
        }
    }

    // ── taking a run back ──

    pub fn undo_run(&mut self) -> Result<(), String> {
        let runs = self.changes.runs();
        if runs.is_empty() {
            println!("{}", self.t("the_installer_hasn_t_changed_any", &[]));
            return Ok(());
        }
        println!("{}", self.t_bold("what_the_installer_changed_newest_first"));
        for (index, (_, time, changes)) in runs.iter().enumerate() {
            println!("\n  {}  {time}", index + 1);
            for change in changes {
                let key = match (&change.how, &change.copy) {
                    (ChangeKind::Written(_), None) => "journal.made",
                    (ChangeKind::Added(_), _) => "journal.added_to",
                    _ => "journal.changed_in",
                };
                println!(
                    "       {}: {}",
                    change.title,
                    self.t(key, &[("file", self.short_path(&change.file).into())])
                );
            }
        }
        let answer = self.asker.ask_for_text(&format!("\n{}", self.t("which_run_to_undo_a_number", &[])));
        let run_number = if answer.is_empty() { Some(1) } else { answer.parse::<usize>().ok() };
        let run = run_number.and_then(|number| runs.get(number.checked_sub(1)?));
        let Some((folder, _, changes)) = run.filter(|_| self.ask_yes_no(&self.t("undo_it", &[]), true))
        else {
            println!("{}", self.t("nothing_undone", &[]));
            return Ok(());
        };
        let skipped_count = changes.iter().rev().filter(|change| !self.undo_change(change)).count();
        let closed_folder = changes::mark_undone(folder).map_err(|e| format!("{}: {e}", folder.display()))?;
        println!("\n{}", self.t("done", &[]));
        if skipped_count > 0 {
            println!("{}", self.t("left_as_they_are_see_above", &[("left", skipped_count.into())]));
        }
        println!(
            "{}",
            self.t("the_copies_from_before_are_in", &[("undone", self.short_path(&closed_folder).into())])
        );
        Ok(())
    }

    /// Undoes one change and tells the user the result. Returns false if it was left as it is.
    fn undo_change(&self, change: &Change) -> bool {
        let file = self.short_path(&change.file);
        let result_text = match changes::undo_change(change) {
            Ok(UndoResult::Removed) => self.t("removed", &[("link", file.into())]),
            Ok(UndoResult::Restored) => self.t("back_as_it_was_in", &[("conf", file.into())]),
            Ok(UndoResult::TextRemoved) => self.t("taken_out_of", &[("conf", file.into())]),
            Ok(UndoResult::Missing) => self.t("is_gone_already", &[("link", file.into())]),
            Ok(UndoResult::ChangedSince) => {
                println!(
                    "  {}: {}",
                    change.title,
                    self.t("has_changed_since_left_as_it", &[("file", file.into())])
                );
                return false;
            }
            Err(e) => {
                println!("  {}: {file}: {e}", change.title);
                return false;
            }
        };
        println!("  {}: {result_text}", change.title);
        self.reload_hyprland_config(&change.file);
        true
    }
}

/// Whether a pill takes this name on the session bus, which only one program can have at a time.
fn takes_bus_name(folders: &Folders, pill: &str, name: &str) -> bool {
    let description = pills::read_pill_config(folders, pill);
    description
        .get("takes")
        .and_then(Json::as_array)
        .into_iter()
        .flatten()
        .any(|taken_name| taken_name == name)
}

pub fn edited_or_error(text: Option<String>) -> Result<String, String> {
    text.ok_or_else(|| "the config can't be changed as it is".into())
}

pub fn is_in_hyprland() -> bool {
    std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE").is_some()
}
