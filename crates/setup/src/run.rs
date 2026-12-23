//! One run of the set-up, step by step: what the user is asked, and what is done with the answers.

use crate::{
    access::{self, Access},
    apps,
    ask::{Asker, Item},
    bars,
    changes::{self, Change, Changes, How, Taken},
    diff, editor, hyprland, login,
    lua::Pair,
    mac,
    packages::{self, Needed, has_program},
    plugins, screens, session, summary, system,
    wide::fit,
};
use ostrobar_core::{
    Object,
    catalogue::{self, Kind},
    config::{self, Config, Texts},
    edit, entries,
    folders::{self, Folders},
    pills,
    problem::Say,
    rows::{self, Names},
};
use serde_json::{Value as Json, json};
use std::{
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

/// The most columns that a pill's description may take in a list.
const ABOUT: usize = 78;
/// The name of the settings pill, where everything that is chosen here can be changed later.
const SETTINGS: &str = "settings";

pub struct Run {
    pub folders: Folders,
    /// Whether this is a dry run, which only shows what would be done and changes nothing.
    pub dry: bool,
    asker: Asker,
    changes: Changes,
    /// The text of the user's config. `config` below is the same text after it has been read, together with
    /// the defaults.
    text: String,
    config: Config,
}

impl Run {
    pub fn new(folders: Folders, dry: bool) -> Self {
        let mut run = Self {
            asker: Asker::new(&folders, "en"),
            changes: Changes::new(&folders.state),
            text: String::new(),
            config: Config::new(&folders.default_config(), &folders.user_config()),
            folders,
            dry,
        };
        let yours = folders::read(&run.folders.user_config()).ok().flatten().unwrap_or_default();
        run.read(yours);
        let language = run.language();
        run.asker.speak(&language);
        run
    }

    /// Returns the language of the user's config if it has one, otherwise the system's. It is English if the
    /// bar doesn't have that language.
    fn language(&self) -> String {
        let own = self.config.own().get("language").and_then(Json::as_str).map(ToOwned::to_owned);
        let system =
            ["LC_ALL", "LC_MESSAGES", "LANG"].into_iter().filter_map(|name| std::env::var(name).ok());
        let system = system.into_iter().find(|value| !value.is_empty()).unwrap_or_default();
        let system = system.split(['_', '.', '@']).next().unwrap_or_default().to_owned();
        let there = self.folders.languages();
        own.into_iter().chain([system]).find(|code| there.contains(code)).unwrap_or_else(|| "en".into())
    }

    fn read(&mut self, text: String) {
        self.config = self.config_of(&text);
        self.text = text;
    }

    // ── for the steps ──

    /// Returns the text of the default config.
    pub fn defaults(&self) -> String {
        folders::read(&self.folders.default_config()).ok().flatten().unwrap_or_default()
    }

    pub fn t(&self, key: &str, values: &[(&str, Say)]) -> String {
        self.asker.t(key, values)
    }

    pub fn bold(&self, key: &str) -> String {
        self.asker.bold(&self.t(key, &[]))
    }

    pub fn ask(&self, question: &str, otherwise: bool) -> bool {
        self.asker.ask(question, otherwise)
    }

    /// Asks a question before something is changed. In a dry run it isn't asked: the user is told that
    /// nothing is written, and the answer is "no".
    pub fn may(&self, question: &str, otherwise: bool) -> bool {
        if self.dry {
            println!("{}", self.t("dry_run_not_written", &[]));
        }
        !self.dry && self.ask(question, otherwise)
    }

    /// Runs a program, which may ask the user something itself. Returns whether it succeeded. In a dry run
    /// the command is only shown.
    pub fn command(&self, words: &[&str]) -> bool {
        println!("  $ {}", words.join(" "));
        self.dry || Command::new(words[0]).args(&words[1..]).status().is_ok_and(|done| done.success())
    }

    /// Starts a program now, the same way as at login. Does nothing outside Hyprland.
    pub fn start_in_hyprland(&self, command: &str) {
        if is_in_hyprland() {
            let quoted = Json::from(command);
            self.command(&["hyprctl", "dispatch", &format!("hl.dsp.exec_cmd({quoted})")]);
        }
    }

    pub fn home(&self) -> PathBuf {
        std::env::home_dir().unwrap_or_default()
    }

    /// Returns the folder where all programs keep their configs, usually `~/.config`.
    pub fn config_folder(&self) -> PathBuf {
        self.folders.configs().into()
    }

    /// Returns a path with ~ for the home folder, such as "~/.config/…".
    pub fn short(&self, path: &Path) -> String {
        match path.strip_prefix(self.home()) {
            Ok(under) => format!("~/{}", under.display()),
            Err(_) => path.display().to_string(),
        }
    }

    /// Returns the command that starts the bar. It is only the name if the bar is installed, otherwise the
    /// whole path.
    pub fn start_command(&self) -> String {
        let name = "ostrobar";
        if has_program(name) { name.into() } else { self.folders.programs.join(name).display().to_string() }
    }

    pub fn many(&self, question: &str, items: &[Item], chosen: Names) -> Names {
        self.asker.many(question, items, chosen)
    }

    pub fn one(&self, question: &str, items: &[Item], now: &str) -> String {
        self.asker.one(question, items, now)
    }

    pub fn line(&self, question: &str) -> String {
        self.asker.line(question)
    }

    pub fn bold_text(&self, text: &str) -> String {
        self.asker.bold(text)
    }

    /// Shows a line that is going to be written.
    pub fn shown(&self, line: &str) {
        println!("  {}", self.asker.bold(&format!("+ {line}")));
    }

    /// Returns an object from the user's own config, without the defaults. It is empty if the config doesn't
    /// have it.
    pub fn own(&self, key: &str) -> Object {
        self.config.own().get(key).and_then(Json::as_object).cloned().unwrap_or_default()
    }

    pub fn default_object(&self, key: &str) -> Object {
        self.config.default_of(key).and_then(Json::as_object).cloned().unwrap_or_default()
    }

    /// Whether an app follows the bar's theme. An app that the config doesn't name does.
    pub fn follows(&self, app: &str) -> bool {
        apps::follows(&self.config, app)
    }

    /// Shows lines and offers to add them at the end of a file. Returns whether they were added.
    pub fn offer(&mut self, what: &str, file: &Path, block: &str) -> Result<bool, String> {
        println!("\n{}", self.t("this_goes_at_the_end_of", &[("conf", self.short(file).into())]));
        for line in block.trim_matches('\n').lines() {
            self.shown(line);
        }
        if !self.may(&self.t("add_it", &[]), true) {
            return Ok(false);
        }
        self.add(&self.t(what, &[]), file, block).map(|()| true)
    }

    /// Shows lines with their replacements and offers to replace them. `question` is the key of the
    /// question's text, and the answer that Enter gives.
    pub fn offer_lines(
        &mut self,
        what: &str,
        file: &Path,
        lines: Vec<Pair>,
        question: (&str, bool),
    ) -> Result<(), String> {
        for (before, after) in &lines {
            println!("  - {before}\n  + {after}");
        }
        if lines.is_empty() || !self.may(&self.t(question.0, &[]), question.1) {
            return Ok(());
        }
        self.replace(what, file, lines)
    }

    /// Changes one of the desktop's settings. If that fails, the user is told and the run continues.
    pub fn set(&mut self, what: &str, schema: &str, key: &str, value: &str) {
        let name = self.t(what, &[]);
        if self.changes.set(&name, schema, key, value).is_err() {
            println!("  {}", self.t("gsettings_couldn_t_set", &[("key", format!("{schema} {key}").into())]));
        }
    }

    /// Returns the current value of one of the bar's settings.
    pub fn text_of(&self, key: &str) -> &str {
        self.config.text(key)
    }

    pub fn is_on(&self, key: &str) -> bool {
        self.config.is_on(key)
    }

    pub fn add(&mut self, name: &str, file: &Path, block: &str) -> Result<(), String> {
        self.changes.add(name, file, block).map_err(|e| format!("{}: {e}", file.display()))?;
        println!("  {name}: {}", self.t("added_to", &[("conf", self.short(file).into())]));
        self.settle(file);
        Ok(())
    }

    /// Makes a file that doesn't exist yet.
    pub fn make(&mut self, name: &str, file: &Path, text: &str) -> Result<(), String> {
        self.changes.write(name, file, text).map_err(|e| format!("{}: {e}", file.display()))?;
        println!("  {name}: {}", self.t("made", &[("path", self.short(file).into())]));
        Ok(())
    }

    pub fn replace(&mut self, what: &str, file: &Path, lines: Vec<(String, String)>) -> Result<(), String> {
        let name = self.t(what, &[]);
        self.changes.replace(&name, file, lines).map_err(|e| e.to_string())?;
        println!("  {name}: {}", self.t("changed_in", &[("conf", self.short(file).into())]));
        self.settle(file);
        Ok(())
    }

    /// Makes Hyprland read its config again. It does this by itself when the file changes, but not always
    /// when the file has been replaced by a new one with the same name.
    fn settle(&self, file: &Path) {
        if file == hyprland::file(self) && is_in_hyprland() {
            _ = Command::new("hyprctl").arg("reload").stdout(Stdio::null()).stderr(Stdio::null()).status();
        }
    }

    // ── the steps ──

    pub fn all(&mut self) -> Result<(), String> {
        println!("{}", self.bold("ostrobar_s_install_helper"));
        if self.dry {
            println!("{}", self.t("dry_run_nothing_is_changed", &[]));
        }
        println!("{}", self.t("enter_keeps_what_s_there_nothing", &[]));
        if !packages::is_there() {
            println!("{}", self.t("this_isn_t_arch_linux_the", &[]));
        }
        if !self.config_is_right()? {
            return Ok(());
        }
        let mut new = self.begun();

        let language = self.choose_language();
        self.asker.speak(&language);
        let access = access::ask(self);
        let kinds = self.kinds();
        let known: Names = kinds.iter().map(|kind| kind.name.clone()).collect();

        self.heading(1, "the_pills_on_the_bar");
        let chosen = self.choose_pills(&kinds, &known);
        let services = self.choose_services(&kinds, &chosen);
        let run: Vec<&Kind> = kinds
            .iter()
            .filter(|kind| chosen.contains(&kind.name) || services.contains(&kind.name))
            .collect();
        new = self.with_extras(&new, &run)?;
        new = self.with_pills(&new, &chosen, &services, &known)?;

        self.heading(2, "the_apps_that_follow_the_theme");
        let mut follow = apps::choose(self);
        let its = apps::changes(self, &follow);
        if !its.is_empty() {
            new = changed(edit::members(&new, "themeApps", &its))?;
        }
        println!("\n{}", self.bold("the_theme"));
        new = self.with_look(&new, &language, &access)?;

        let path = self.short(&self.folders.user_config());
        self.asker.heading(3, &self.t("your_config", &[("config_path", path.into())]));
        self.write_config(&new)?;

        self.heading(4, "packages");
        let mut needed = Needed::new();
        run.iter().for_each(|kind| self.needed_by(kind, &mut needed));
        for package in self.asker.packages_of(&language) {
            let who = self.t("language", &[("who", self.asker.name_of(&language).into())]);
            needed.entry(package).or_default().push(who);
        }
        apps::packages(self, &follow, &mut needed);
        access.packages(self, &mut needed);
        packages::install(self, needed);
        let pills: Names = run.iter().map(|kind| kind.name.clone()).collect();
        self.offer_their_own(&pills)?;

        self.heading(5, "hyprland_s_config");
        hyprland::lines(self, &pills)?;
        screens::choose(self)?;
        let needs = |package: &str| run.iter().any(|kind| kind.needs.iter().any(|one| one == package));
        if needs(session::CLIPBOARD) {
            session::clipboard(self)?;
        }
        session::input_method(self)?;
        mac::top_row(self);
        access::set_up(self, &access)?;
        plugins::lens(self, false)?;
        plugins::capture(self, false)?;

        self.heading(6, "apps_in_the_theme");
        // If the user didn't let the config be written, what the config says is used, not what was chosen.
        if !self.dry {
            follow.retain(|app| self.follows(app));
        }
        apps::hook_up(self, &follow, needs(apps::LOCK))?;
        if pills.iter().any(|pill| takes(&self.folders, pill, session::NOTIFICATIONS)) {
            session::other_notifier(self);
        }
        let others = bars::look_for_others(self);

        self.heading(7, "setup.at_login");
        self.start(others);
        login::into_hyprland(self, access.has(access::READER))?;
        if !chosen.contains(SETTINGS) {
            editor::by_hand(self);
        }
        access::keys_to_begin_with(self, &access);
        Ok(())
    }

    /// Sets up only the accessibility aids.
    pub fn access_alone(&mut self) -> Result<(), String> {
        if !self.config_is_right()? {
            return Ok(());
        }
        let access = access::ask(self);
        let theme = ("theme", json!(access.theme(self.config.text("theme"))));
        let new = self.with_settings(&self.begun(), access.settings(self).into_iter().chain([theme]))?;
        self.write_config(&new)?;
        let mut needed = Needed::new();
        access.packages(self, &mut needed);
        packages::install(self, needed);
        access::set_up(self, &access)?;
        access::keys_to_begin_with(self, &access);
        Ok(())
    }

    /// Prints which of the parts that have a run of their own are set up, as JSON for the settings (⚙).
    pub fn status(&mut self) -> Result<(), String> {
        let mut all = json!({ "access": access::status(self) });
        for (plugin, is_loaded) in plugins::loaded() {
            all[plugin] = is_loaded;
        }
        println!("{all}");
        Ok(())
    }

    /// Returns every pill that can be chosen.
    pub fn kinds(&self) -> Vec<Kind> {
        catalogue::all(&self.folders, &self.asker.words.code)
    }

    /// Adds the packages that a pill needs to `needed`. If the pill comes in a package that isn't installed,
    /// that is the only one, because it brings the others.
    pub fn needed_by(&self, kind: &Kind, needed: &mut Needed) {
        let all = kind.package.as_ref().map_or(&kind.needs[..], std::slice::from_ref);
        for package in all {
            let who = self.t("pill", &[("who", kind.title.as_str().into())]);
            needed.entry(package.clone()).or_default().push(who);
        }
    }

    /// Offers what each pill has to set up itself. The list of pills is read again, because a pill that was
    /// installed just now has only now got its set-up script.
    pub fn offer_their_own(&mut self, pills: &Names) -> Result<(), String> {
        for kind in self.kinds().iter().filter(|kind| pills.contains(&kind.name)) {
            kind.system.iter().for_each(|system| system::offer(self, system));
            if kind.setup {
                crate::pills::set_up(self, kind)?;
            }
        }
        Ok(())
    }

    pub fn heading(&self, number: usize, key: &str) {
        self.asker.heading(number, &self.t(key, &[]));
    }

    /// Returns the pills that are on the bar, including those on the bars of particular screens.
    pub fn on_the_bar(&self, known: &Names) -> Names {
        let all = ["bar", "monitors"].into_iter().filter_map(|key| self.config.data().get(key));
        all.flat_map(|rows| rows::names(rows, known)).collect()
    }

    /// Whether the pill is already kept for the services it gives.
    pub fn now_kept(&self, pill: &str) -> bool {
        self.config.services().iter().any(|kept| kept.name == pill)
    }

    /// Returns a pill's current settings. If the pill is there several times, they are the settings of the
    /// first one.
    pub fn now_of(&self, pill: &str) -> Object {
        let file = pills::about(&self.folders, pill);
        let mut its = file.get("settings").and_then(Json::as_object).cloned().unwrap_or_default();
        let mut all = summary::settings(&self.config);
        its.extend(all.remove(pill).and_then(|all| all.into_values().next()).unwrap_or_default());
        its
    }

    /// Reads another text as if it were the user's config, with the same defaults.
    pub fn config_of(&self, text: &str) -> Config {
        let mut config = Config::new(&self.folders.default_config(), &self.folders.user_config());
        config.read(Texts { defaults: &self.defaults(), yours: text, last_good: "" });
        config
    }

    /// The config, after it has been read.
    pub fn config(&self) -> &Config {
        &self.config
    }

    /// Returns a language's name in that language.
    pub fn name_of(&self, code: &str) -> String {
        self.asker.name_of(code)
    }

    /// Returns the code of the language that this run uses.
    pub fn spoken(&self) -> &str {
        &self.asker.words.code
    }

    /// Returns the config in effect, including the defaults.
    pub fn now(&self) -> &Object {
        self.config.data()
    }

    /// Returns the text of the user's config to make changes in, or the text of a new config if there is
    /// none.
    pub fn begun(&self) -> String {
        if self.text.trim().is_empty() { edit::NEW.to_owned() } else { self.text.clone() }
    }

    /// Returns the config `src` with these settings, leaving out those that already have that value.
    fn with_settings<'a>(
        &self,
        src: &str,
        all: impl IntoIterator<Item = (&'a str, Json)>,
    ) -> Result<String, String> {
        all.into_iter()
            .filter(|(key, value)| self.config.data().get(*key) != Some(value))
            .try_fold(src.to_owned(), |src, (key, value)| changed(edit::value(&src, key, Some(&value))))
    }

    /// Checks that the user's config can be read. If it can't, the user can go back to the last version that
    /// worked, start again from the defaults, or stop and correct it. Returns false if the config still can't
    /// be read as it is, so that the run has to stop.
    pub fn config_is_right(&mut self) -> Result<bool, String> {
        let Err(mistake) = config::object(&self.text) else { return Ok(true) };
        if self.text.trim().is_empty() {
            return Ok(true);
        }
        let line = ("line", mistake.line.into());
        let key = if mistake.comma { "a_comma_missing_at_the_end" } else { "line" };
        let at = self.t(key, &[line]);
        let path = self.short(&self.folders.user_config());
        println!("\n{} ({path}): {at}", self.bold("your_config_can_t_be_read"));
        let last = folders::read(&self.folders.last_good_config()).ok().flatten();
        let last = last.filter(|text| config::object(text).is_ok());
        let last_one = last.as_ref().map(|_| ("restore", "go_back_to_the_last_version"));
        let ways = last_one
            .into_iter()
            .chain([("defaults", "start_over_from_the_defaults_an"), ("stop", "stop_here_and_fix_it_by")]);
        let ways: Vec<_> = ways.map(|(key, text)| Item::new(key, &self.t(text, &[]), "")).collect();
        let new = match self.asker.one("", &ways, "stop").as_str() {
            "restore" => last.unwrap_or_default(),
            "defaults" => edit::NEW.into(),
            _ => {
                println!("{}", self.t("left_as_it_is_the_mistake", &[("where", at.into())]));
                return Ok(false);
            }
        };
        println!("{}", self.t("your_file_is_backed_up_before", &[]));
        self.write_config(&new)?;
        // A dry run doesn't write the config, but the questions that follow are asked as if it had.
        if self.dry {
            self.read(new.clone());
        }
        Ok(self.text == new)
    }

    fn choose_language(&self) -> String {
        let all: Vec<_> = self.folders.languages();
        let all: Vec<_> = all.iter().map(|code| Item::new(code, &self.asker.name_of(code), "")).collect();
        println!("\n{}", self.bold("the_language"));
        self.asker.one(&format!("{}:", self.t("the_language", &[])), &all, &self.language())
    }

    fn choose_pills(&self, kinds: &[Kind], known: &Names) -> Names {
        let own = self.config.own().contains_key("bar") || self.config.own().contains_key("monitors");
        println!(
            "{}\n",
            self.t(if own { "chosen_the_ones_on_your_bar" } else { "chosen_the_default_bar_taken_off" }, &[])
        );
        let all: Vec<_> = kinds.iter().map(|k| Item::new(&k.name, &k.title, &fit(&k.about, ABOUT))).collect();
        self.asker.many(&format!("{}.", self.t("the_pills_on_the_bar", &[])), &all, self.on_the_bar(known))
    }

    /// Asks which of the pills that aren't on the bar should run anyway, for the services they give without
    /// it.
    fn choose_services(&self, kinds: &[Kind], chosen: &Names) -> Names {
        let offered = kinds.iter().filter(|kind| !chosen.contains(&kind.name));
        let offered: Vec<_> = offered
            .filter_map(|kind| Some(Item::new(&kind.name, &kind.title, kind.gives.as_ref()?)))
            .collect();
        if offered.is_empty() {
            return Names::new();
        }
        println!("\n{}\n{}\n", self.bold("background_services_only"), self.t("a_pill_is_also_what_it", &[]));
        let now = self
            .config
            .services()
            .into_iter()
            .map(|pill| pill.name)
            .filter(|name| offered.iter().any(|item| item.key == *name))
            .collect();
        self.asker.many(&self.t("which_pills_do_you_add_as", &[]), &offered, now)
    }

    /// Asks what the pills should give each other. The items that are on are chosen at first, or all of them
    /// if the config doesn't have "extras".
    fn with_extras(&self, src: &str, kinds: &[&Kind]) -> Result<String, String> {
        let all = kinds
            .iter()
            .flat_map(|kind| kind.extras.iter().map(move |(id, says)| Item::new(id, &kind.title, says)));
        let all: Vec<_> = all.collect();
        if all.is_empty() {
            return Ok(src.into());
        }
        println!("\n{}\n{}\n", self.bold("extras"), self.t("pills_can_also_work_together_the", &[]));
        let own = self.config.own().get("extras").and_then(Json::as_object);
        let is_on = |id: &str| own.is_none_or(|own| own.get(id) == Some(&Json::Bool(true)));
        let now = all.iter().filter(|item| is_on(&item.key)).map(|item| item.key.clone()).collect();
        let chosen = self.asker.many(&self.t("which_extras_do_you_turn_on", &[]), &all, now);
        if own.is_none() && chosen.is_empty() {
            return changed(edit::value(src, "extras", Some(&json!({}))));
        }
        let change = |item: &&Item| own.is_none() || chosen.contains(&item.key) != is_on(&item.key);
        let value = |item: &Item| if chosen.contains(&item.key) { Json::Bool(true) } else { Json::Null };
        let changes: Object = all.iter().filter(change).map(|item| (item.key.clone(), value(item))).collect();
        let out = changed(edit::members(src, "extras", &changes))?;
        // If the last item is removed, "extras" disappears with it, and the next run would suggest all of
        // them again. An empty object prevents that.
        let is_said = config::object(&out).is_ok_and(|config| config.contains_key("extras"));
        if is_said { Ok(out) } else { changed(edit::value(&out, "extras", Some(&json!({})))) }
    }

    fn with_pills(
        &self,
        src: &str,
        chosen: &Names,
        services: &Names,
        known: &Names,
    ) -> Result<String, String> {
        let mut out = src.to_owned();
        let object = |value: Option<&Json>| value.and_then(Json::as_object).cloned().unwrap_or_default();
        let (now, default) = (object(self.config.data().get("bar")), object(self.config.default_of("bar")));
        // A pill that is only on the bar of a particular screen has its place already, so it isn't added to
        // the bar of the other screens.
        let screens = object(self.config.data().get("monitors"));
        let there = rows::names(&Json::Object(now.clone()), known);
        let only_there = rows::names(&Json::Object(screens.clone()), known);
        let on_the_bar: Names = chosen
            .iter()
            .filter(|name| there.contains(*name) || !only_there.contains(*name))
            .cloned()
            .collect();
        // If the user's config has no bar, there is nothing of the user's to keep in it, so the bar is made
        // of the chosen pills only.
        let own = if self.config.own().contains_key("bar") { now.clone() } else { Object::new() };
        let mut bar = Json::Object(rows::with(&own, &default, &on_the_bar, known));
        for kind in self.kinds().iter().filter(|kind| on_the_bar.contains(&kind.name)) {
            if let Some(key) = &kind.several {
                bar = entries::told_apart(&bar, self.config.data(), &kind.name, key);
            }
        }
        let bar = object(Some(&bar));
        if bar != now {
            out = changed(edit::rows(&out, "bar", &bar))?;
        }
        let fewer = rows::only(&screens, chosen, known);
        if fewer != screens {
            out = changed(edit::rows(&out, "monitors", &fewer))?;
        }
        // The entries that stay keep their settings.
        let name_of = |entry: &Json| match entry {
            Json::String(name) => name.clone(),
            _ => entry.as_object().and_then(|o| o.keys().next().cloned()).unwrap_or_default(),
        };
        let now = self.config.data().get("services").and_then(Json::as_array).cloned().unwrap_or_default();
        let mut kept: Vec<_> =
            now.iter().filter(|entry| services.contains(&name_of(entry))).cloned().collect();
        let new = services.iter().filter(|name| !now.iter().any(|entry| name_of(entry) == **name));
        kept.extend(new.map(|name| json!(name)));
        if kept != now {
            out = changed(edit::value(&out, "services", Some(&Json::Array(kept))))?;
        }
        Ok(out)
    }

    fn with_look(&self, src: &str, language: &str, access: &Access) -> Result<String, String> {
        let themes: Vec<_> = self.folders.themes().iter().map(|name| Item::new(name, name, "")).collect();
        let theme = self.asker.one(
            &format!("{}:", self.t("the_theme", &[])),
            &themes,
            &access.theme(self.config.text("theme")),
        );
        println!("\n{}: {}", self.bold("the_cards"), self.t("a_pill_s_card_opens_on", &[]));
        let hover = self.ask(&self.t("open_the_cards_on_hover_as", &[]), self.config.is_on("hoverPeek"));
        println!(
            "\n{}: {}",
            self.bold("the_keyboard_on_the_bar"),
            self.t("super_b_then_the_arrows_enter", &[])
        );
        let vim = self.ask(&self.t("h_j_k_l_as_the", &[]), self.config.is_on("keyboardVim"));
        let chosen = [("theme", json!(theme)), ("hoverPeek", json!(hover)), ("keyboardVim", json!(vim))];
        let out = self.with_settings(src, chosen.into_iter().chain(access.settings(self)))?;
        // A language that differs from the system's is written even if it is the default. Otherwise the next
        // run would suggest the system's language.
        if self.language() == language && self.config.text("language") == language {
            return Ok(out);
        }
        changed(edit::value(&out, "language", Some(&json!(language))))
    }

    /// Shows what changes in the config, and writes it if the user agrees.
    pub fn write_config(&mut self, new: &str) -> Result<(), String> {
        let path = self.folders.user_config();
        let is_there = path.exists();
        if new == self.text || !is_there && new == edit::NEW {
            println!("{}", self.t("your_config_nothing_to_change", &[]));
            return Ok(());
        }
        let lines = || {
            println!("\n{}", self.t("lines_in_the_file", &[]));
            for line in diff::changed(&self.text, new) {
                println!("  {}", self.asker.bold(&line));
            }
        };
        let said = summary::of(self, &self.text, new);
        said.iter().for_each(|line| println!("  • {line}"));
        // Some changes can't be described in words, such as a changed comment, or any change to a config with
        // a mistake in it. Then the changed lines are shown.
        if said.is_empty() || self.dry {
            lines();
        }
        let shown = self.short(&path);
        if self.dry {
            println!("{}", self.t("dry_run_not_saved", &[]));
            return Ok(());
        }
        let make = self.t("make_your_config", &[("path", shown.as_str().into())]);
        let question = if is_there { self.t("update_your_config", &[]) } else { make };
        if !self.asker.ask_or_more(&format!("\n{question}"), true, lines) {
            println!("{}", self.t("left_as_it_was", &[]));
            return Ok(());
        }
        // If the bar or the user has written to the file in the meantime, that isn't overwritten.
        if folders::read(&path).ok().flatten().unwrap_or_default() != self.text {
            return Err(format!("{shown}: it has changed meanwhile"));
        }
        let name = self.t("your_config", &[("config_path", shown.as_str().into())]);
        let copy = self.changes.write(&name, &path, new).map_err(|e| format!("{shown}: {e}"))?;
        println!(
            "{}",
            match copy {
                Some(copy) => {
                    let copy = self.short(&copy);
                    self.t(
                        "updated_a_copy_from_before_is",
                        &[("path", shown.into()), ("backup", copy.into())],
                    )
                }
                None => self.t("made", &[("path", shown.into())]),
            }
        );
        self.read(new.into());
        Ok(())
    }

    /// Offers to start the bar now. `others` is whether another bar is running in its place, and then the
    /// usual answer is "no".
    fn start(&self, others: bool) {
        let program = self.folders.programs.join("ostrobar");
        let asked =
            Command::new(program).args(["bar", "pills"]).stdout(Stdio::null()).stderr(Stdio::null()).status();
        if asked.is_ok_and(|done| done.success()) {
            println!("\n{}", self.t("the_bar_is_running_it_follows", &[]));
            return;
        }
        let command = self.start_command();
        // Outside Hyprland the bar can't be started. How to get into Hyprland is explained in the next step.
        if !is_in_hyprland() {
            return;
        }
        if !self.dry && self.ask(&format!("\n{}", self.t("start_the_bar_now", &[])), !others) {
            self.start_in_hyprland(&command);
        } else {
            println!("\n{}", self.t("start_it_with", &[("target", command.into())]));
        }
    }

    // ── taking a run back ──

    pub fn undo(&mut self) -> Result<(), String> {
        let runs = self.changes.runs();
        if runs.is_empty() {
            println!("{}", self.t("the_installer_hasn_t_changed_any", &[]));
            return Ok(());
        }
        println!("{}", self.bold("what_the_installer_changed_newest_first"));
        for (n, (_, when, list)) in runs.iter().enumerate() {
            println!("\n  {}  {when}", n + 1);
            for change in list {
                let key = match (&change.how, &change.copy) {
                    (How::Written(_), None) => "journal.made",
                    (How::Added(_), _) => "journal.added_to",
                    _ => "journal.changed_in",
                };
                println!(
                    "       {}: {}",
                    change.what,
                    self.t(key, &[("file", self.short(&change.file).into())])
                );
            }
        }
        let said = self.asker.line(&format!("\n{}", self.t("which_run_to_undo_a_number", &[])));
        let which = if said.is_empty() { Some(1) } else { said.parse::<usize>().ok() };
        let run = which.and_then(|n| runs.get(n.checked_sub(1)?));
        let Some((folder, _, list)) = run.filter(|_| self.ask(&self.t("undo_it", &[]), true)) else {
            println!("{}", self.t("nothing_undone", &[]));
            return Ok(());
        };
        let left = list.iter().rev().filter(|change| !self.take_back(change)).count();
        let closed = changes::close(folder).map_err(|e| format!("{}: {e}", folder.display()))?;
        println!("\n{}", self.t("done", &[]));
        if left > 0 {
            println!("{}", self.t("left_as_they_are_see_above", &[("left", left.into())]));
        }
        println!("{}", self.t("the_copies_from_before_are_in", &[("undone", self.short(&closed).into())]));
        Ok(())
    }

    /// Undoes one change and tells the user the result. Returns false if it was left as it is.
    fn take_back(&self, change: &Change) -> bool {
        let file = self.short(&change.file);
        let said = match changes::take_back(change) {
            Ok(Taken::Removed) => self.t("removed", &[("link", file.into())]),
            Ok(Taken::Back) => self.t("back_as_it_was_in", &[("conf", file.into())]),
            Ok(Taken::Out) => self.t("taken_out_of", &[("conf", file.into())]),
            Ok(Taken::Gone) => self.t("is_gone_already", &[("link", file.into())]),
            Ok(Taken::Changed) => {
                println!(
                    "  {}: {}",
                    change.what,
                    self.t("has_changed_since_left_as_it", &[("file", file.into())])
                );
                return false;
            }
            Err(e) => {
                println!("  {}: {file}: {e}", change.what);
                return false;
            }
        };
        println!("  {}: {said}", change.what);
        self.settle(&change.file);
        true
    }
}

/// Whether a pill takes this name on the session bus, which only one program can have at a time.
fn takes(folders: &Folders, pill: &str, name: &str) -> bool {
    let about = pills::about(folders, pill);
    about.get("takes").and_then(Json::as_array).into_iter().flatten().any(|one| one == name)
}

pub fn changed(text: Option<String>) -> Result<String, String> {
    text.ok_or_else(|| "the config can't be changed as it is".into())
}

pub fn is_in_hyprland() -> bool {
    std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE").is_some()
}
