//! The calendar's set-up. It makes khal's config, asks where the calendars come from, and makes vdirsyncer
//! sync them.

use crate::change;
use ostrobar_pill::{
    is_installed, keyring, run_succeeds,
    setup::{SetupSession, SetupSteps},
    text_setting,
    web::{self, Request, RequestError},
};
use std::{
    fs,
    os::unix::fs::{OpenOptionsExt, PermissionsExt},
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

pub const SETUP_STEPS: SetupSteps = SetupSteps { status, run: run_setup, undo: None };

/// The name of the service that the password is saved under in the keyring. The name can't change: users have
/// passwords saved under it.
const KEYRING_SERVICE: &str = "ostrobar-calendar";
const GOOGLE_ACCOUNT: &str = "google-client";
const GOOGLE_LOGIN_PACKAGE: &str = "python-aiohttp-oauthlib";
const SYNC_TIMER: &str = "vdirsyncer.timer";
/// The date formats that khal must use, because the pill gives khal its dates that way.
const DATE_SETTINGS: [(&str, &str); 5] = [
    ("dateformat", "%Y-%m-%d"),
    ("longdateformat", "%Y-%m-%d"),
    ("datetimeformat", "%Y-%m-%d %H:%M"),
    ("longdatetimeformat", "%Y-%m-%d %H:%M"),
    ("timeformat", "%H:%M"),
];
/// The servers that the set-up knows: the name, the address, and the key of a text with something the user
/// should know. An address with `<` in it has a part that the user must fill in.
const SERVERS: [(&str, &str, &str); 5] = [
    ("Nextcloud", "https://<your server>/remote.php/dav/", "your_nextcloud_s_address"),
    ("Fastmail", "https://caldav.fastmail.com/", "an_app_password_settings_privacy_security"),
    ("iCloud", "https://caldav.icloud.com/", "an_app_specific_password_account_apple"),
    ("mailbox.org", "https://dav.mailbox.org/", ""),
    ("Posteo", "https://posteo.de:8443/", ""),
];
const PROPFIND_BODY: &str = "<?xml version=\"1.0\"?><d:propfind xmlns:d=\"DAV:\"><d:prop><d:current-user-principal/></d:prop></d:propfind>";

/// Where the calendars come from.
enum CalendarSource {
    /// A vdirsyncer config that already existed.
    ExistingConfig,
    NewConfig,
    ThisComputer,
}

fn khal_config_path(session: &SetupSession) -> PathBuf {
    session.folders.all_configs_folder().join("khal/config")
}

/// The folder for the calendars, as it is written in the setting. It can start with "~/".
fn folder_setting(session: &SetupSession) -> &str {
    text_setting(&session.settings, "folder").trim_end_matches('/')
}

fn status(session: &SetupSession) -> Option<String> {
    if !khal_config_path(session).exists() {
        return None;
    }
    if let Ok(text) = fs::read_to_string(change::vdirsyncer_config_path()) {
        let names = pair_names(&text, session, "no_pairs_status");
        return Some(session.t("khal_and_vdirsyncer", &[("pairs", names.into())]));
    }
    let entries = fs::read_dir(crate::calendars_folder(&session.settings)).into_iter().flatten().flatten();
    let count = entries.filter(|entry| entry.path().is_dir()).count();
    (count > 0).then(|| session.t("khal_calendars_on_this_computer", &[("count", count.into())]))
}

/// Returns the names of the pairs in a vdirsyncer config, or the text `none_key` if there aren't any.
fn pair_names(text: &str, session: &SetupSession, none_key: &str) -> String {
    let read_name =
        |line: &str| Some(line.trim().strip_prefix("[pair ")?.split(']').next()?.trim().to_owned());
    let names: Vec<_> = text.lines().filter_map(read_name).collect();
    if names.is_empty() { session.t(none_key, &[]) } else { names.join(", ") }
}

fn run_setup(session: &mut SetupSession) -> Result<(), String> {
    session.print_text("calendar_your_calendars_synced_by_vdirsyncer");
    if !is_installed("khal") {
        return Err(session.t("khal_isn_t_installed_pacman_s", &[]));
    }
    if !set_up_khal(session)? {
        return Ok(());
    }
    match choose_source(session)? {
        None => {
            session.print_text("nothing_more_set_up_run_this");
            return Ok(());
        }
        Some(CalendarSource::ExistingConfig) => enable_sync_timer(session),
        Some(CalendarSource::NewConfig) if run_first_sync(session) => enable_sync_timer(session),
        Some(CalendarSource::NewConfig | CalendarSource::ThisComputer) => {}
    }
    show_found_calendars(session);
    Ok(())
}

// ── khal ──

/// Makes sure that khal's config works with the pill. Returns false if the user said no to that.
fn set_up_khal(session: &SetupSession) -> Result<bool, String> {
    let path = khal_config_path(session);
    let Ok(text) = fs::read_to_string(&path) else {
        println!();
        println!(
            "{}",
            session.t("khal_has_no_config_yet_one", &[("folder", folder_setting(session).into())])
        );
        return write_config(session, &path, &new_khal_config(folder_setting(session)), 0o644);
    };
    let path_text = path.display().to_string();
    let khal_value = || ("config_file", path_text.as_str().into());
    let find_value = |key: &str| text.lines().find_map(|line| setting_value(line, key));
    if DATE_SETTINGS[..2].iter().all(|(key, value)| find_value(key) == Some(value)) {
        println!("\n{}", session.t("khal_s_config_dates_as_yyyy", &[khal_value()]));
        return Ok(true);
    }
    let current_format =
        find_value("dateformat").map_or_else(|| session.t("your_language_does", &[]), Into::into);
    println!(
        "\n{}",
        session.t("khal_s_config_writes_dates_as", &[khal_value(), ("dateformat", current_format.into())])
    );
    session.print_text("hands_khal_dates_as_yyyy_mm");
    write_config(session, &path, &set_date_formats(&text), 0o644)
}

fn new_khal_config(folder: &str) -> String {
    let date_lines: String = DATE_SETTINGS.iter().map(|(key, value)| format!("{key} = {value}\n")).collect();
    format!(
        "# khal: the calendars the ostrobar calendar pill shows (made by its set-up)\n[calendars]\n[[calendars]]\n\
         path = {folder}/*\ntype = discover\n\n[locale]\n# dates as YYYY-MM-DD: the calendar pill hands khal dates that way\n\
         {date_lines}firstweekday = 0\nweeknumbers = left\n"
    )
}

/// Returns the value if the line is this setting.
fn setting_value<'a>(line: &'a str, key: &str) -> Option<&'a str> {
    let (name, value) = line.split_once('=')?;
    (name.trim() == key).then(|| value.trim())
}

/// Changes the date settings where they are. Those that are missing are added first in `[locale]`.
fn set_date_formats(text: &str) -> String {
    let mut lines: Vec<String> = text.lines().map(Into::into).collect();
    for (key, value) in DATE_SETTINGS {
        if let Some(line) = lines.iter_mut().find(|line| setting_value(line, key).is_some()) {
            let indent = line.len() - line.trim_start().len();
            *line = format!("{}{key} = {value}", &line[..indent]);
            continue;
        }
        let section_index = lines.iter().position(|line| line.trim() == "[locale]").unwrap_or_else(|| {
            lines.extend([String::new(), "[locale]".into()]);
            lines.len() - 1
        });
        lines.insert(section_index + 1, format!("{key} = {value}"));
    }
    lines.join("\n") + "\n"
}

// ── where they come from ──

fn choose_source(session: &SetupSession) -> Result<Option<CalendarSource>, String> {
    let path = change::vdirsyncer_config_path();
    if let Ok(text) = fs::read_to_string(&path) {
        let names = pair_names(&text, session, "no_pairs");
        let values = [("config_file", path.display().to_string().into()), ("pairs", names.into())];
        println!("\n{}", session.t("vdirsyncer_is_set_up_already_it", &values));
        return Ok(Some(CalendarSource::ExistingConfig));
    }
    println!();
    session.print_text("where_do_your_calendars_come_from");
    let choices = [
        session.t("an_online_calendar_over_caldav_nextcloud", &[]),
        "Google Calendar".into(),
        session.t("only_this_computer_no_syncing", &[]),
    ];
    Ok(match session.ask_choice(&session.t("a_number_enter_stop_here", &[]), &choices) {
        Some(0) => set_up_caldav(session)?.then_some(CalendarSource::NewConfig),
        Some(1) => set_up_google(session)?.then_some(CalendarSource::NewConfig),
        Some(_) => create_local_calendar(session)?.then_some(CalendarSource::ThisComputer),
        None => None,
    })
}

fn set_up_caldav(session: &SetupSession) -> Result<bool, String> {
    if !keyring::has_keyring() {
        println!();
        session.print_text("no_secret_service_is_running_so");
        for text_key in
            ["keepassxc_tools_settings_secret_service_integration", "gnome_keyring_pacman_s_gnome_keyring"]
        {
            println!("  {}", session.t(text_key, &[]));
        }
        session.print_text("then_run_this_again");
        return Ok(false);
    }
    println!();
    session.print_text("which_server");
    let mut choices: Vec<_> =
        SERVERS.iter().map(|(name, _, note)| name_with_note(session, name, note)).collect();
    choices.push(name_with_note(
        session,
        &session.t("another", &[]),
        "the_caldav_address_your_provider_gives",
    ));
    let Some(chosen_index) = session.ask_choice(&session.t("a_number", &[]), &choices) else {
        return Ok(false);
    };
    let known_address = SERVERS.get(chosen_index).map_or("", |(_, address, _)| address);
    let address = match known_address {
        "" => session.ask_text(&session.t("the_address", &[]), ""),
        example if example.contains('<') => {
            session.ask_text(&session.t("the_address_like", &[("url", example.into())]), "")
        }
        address => session.ask_text(&session.t("the_address", &[]), address),
    };
    let user = session.ask_text(&session.t("your_user_name_often_your_email", &[]), "");
    if !address.starts_with("https://") || user.is_empty() {
        println!("  {}", session.t("an_https_address_and_a_user", &[]));
        return Ok(false);
    }
    if session.is_dry_run {
        session.print_text("dry_run_no_password_asked_for");
    } else if !ask_and_save_password(session, &address, &user) {
        return Ok(false);
    }
    let remote = format!(
        "type = \"caldav\"\nurl = {}\nusername = {}\npassword.fetch = {}\n",
        quote_json(&address),
        quote_json(&user),
        keyring_command(&user)
    );
    write_vdirsyncer_config(session, &remote)
}

fn name_with_note(session: &SetupSession, name: &str, note_key: &str) -> String {
    if note_key.is_empty() { name.into() } else { format!("{name}  ({})", session.t(note_key, &[])) }
}

/// Asks for the password, tries it and saves it in the keyring. Returns false if it wasn't saved.
fn ask_and_save_password(session: &SetupSession, address: &str, user: &str) -> bool {
    for _ in 0..3 {
        let password = session.ask_secret(&session.t("the_password_not_shown_enter_to", &[]));
        if password.is_empty() {
            return false;
        }
        match check_login(address, user, &password) {
            Ok(()) => {
                let label = format!("Calendar {user} (ostrobar)");
                return save_secret(session, user, &label, &password, Some("it_works_and_the_password_is"));
            }
            Err(problem) => println!("  {}", session.t("that_didn_t_work", &[("why", problem.into())])),
        }
    }
    false
}

/// Checks whether the server accepts the user and the password. It asks what every `CalDAV` program asks
/// first.
fn check_login(address: &str, user: &str, password: &str) -> Result<(), String> {
    let request = Request {
        address: address.into(),
        headers: vec!["Depth: 0".into(), "Content-Type: application/xml".into()],
        body: Some(PROPFIND_BODY.into()),
        method: "PROPFIND".into(),
        login: Some((user.into(), password.into())),
    };
    match web::send(&request, &web::user_agent("calendar")) {
        // The server has moved the calendar to another address. It accepted the user, and vdirsyncer follows
        // the new address.
        Ok(_) | Err(RequestError::ErrorStatus { status: 301 | 302 | 307 | 308, .. }) => Ok(()),
        Err(error) => Err(error.to_string()),
    }
}

fn save_secret(
    session: &SetupSession,
    account: &str,
    label: &str,
    secret: &str,
    success_key: Option<&str>,
) -> bool {
    let is_saved =
        keyring::save_secret(KEYRING_SERVICE, account, label, secret, keyring::UNLOCK_TIME_LIMIT_SECONDS)
            .is_ok();
    let text_key = if is_saved { success_key } else { Some("the_secret_service_didn_t_take") };
    text_key.iter().for_each(|key| println!("  {}", session.t(key, &[])));
    is_saved
}

fn set_up_google(session: &SetupSession) -> Result<bool, String> {
    println!();
    session.print_text("google_wants_every_app_that_reads");
    session.print_text("free_a_few_minutes");
    let steps = [
        "console_cloud_google_com_a_new",
        "apis_services_library_google_calendar_api",
        "oauth_consent_screen_external_add_your",
        "credentials_create_credentials_oauth_client_id",
        "copy_its_client_id_and_client",
    ];
    for (index, step) in steps.iter().enumerate() {
        println!("  {}. {}", index + 1, session.t(step, &[]));
    }
    session.print_text("vdirsyncer_then_opens_google_in_your");
    if is_installed("pacman") && !run_succeeds(&["pacman", "-T", GOOGLE_LOGIN_PACKAGE]) {
        println!();
        session.print_text("vdirsyncer_needs_python_aiohttp_oauthlib_for");
        if !session.run(&["sudo", "pacman", "-S", "--needed", GOOGLE_LOGIN_PACKAGE]) {
            return Ok(false);
        }
    }
    if !keyring::has_keyring() {
        println!();
        session.print_text("no_secret_service_is_running_to");
        session.print_text("integration_or_gnome_keyring_then_run");
        return Ok(false);
    }
    println!();
    let client_id = session.ask_text(&session.t("the_client_id", &[]), "");
    if client_id.is_empty() {
        return Ok(false);
    }
    if session.is_dry_run {
        session.print_text("dry_run_no_secret_asked_for");
    } else {
        let secret = session.ask_secret(&session.t("the_client_secret_not_shown", &[]));
        if secret.is_empty()
            || !save_secret(session, GOOGLE_ACCOUNT, "Google calendar client (ostrobar)", &secret, None)
        {
            return Ok(false);
        }
    }
    let remote = format!(
        "type = \"google_calendar\"\ntoken_file = \"~/.local/share/vdirsyncer/google-token\"\nclient_id = {}\n\
         client_secret.fetch = {}\n",
        quote_json(&client_id),
        keyring_command(GOOGLE_ACCOUNT)
    );
    write_vdirsyncer_config(session, &remote)
}

/// Writes a text as JSON, which is what vdirsyncer's config uses.
fn quote_json(text: &str) -> String {
    serde_json::Value::from(text).to_string()
}

/// Returns the setting that makes vdirsyncer read a secret from the keyring, so that the secret itself is
/// never in the file.
fn keyring_command(account: &str) -> String {
    serde_json::json!(["command", "secret-tool", "lookup", "service", KEYRING_SERVICE, "account", account])
        .to_string()
}

fn write_vdirsyncer_config(session: &SetupSession, remote_settings: &str) -> Result<bool, String> {
    let folder = folder_setting(session);
    let text = format!(
        "# vdirsyncer: your calendars, synced into {folder} (made by the set-up of ostrobar's calendar).\n\
         # {SYNC_TIMER} runs `vdirsyncer sync` every 15 minutes.\n[general]\nstatus_path = \"~/.local/share/vdirsyncer/status/\"\n\n\
         [pair calendar]\na = \"calendar_remote\"\nb = \"calendar_local\"\ncollections = [\"from a\"]\n\
         metadata = [\"color\", \"displayname\"]\nconflict_resolution = \"a wins\"\n\n[storage calendar_remote]\n{remote_settings}\n\
         [storage calendar_local]\ntype = \"filesystem\"\npath = {}\nfileext = \".ics\"\n",
        quote_json(&format!("{folder}/"))
    );
    write_config(session, &change::vdirsyncer_config_path(), &text, 0o600)
}

fn create_local_calendar(session: &SetupSession) -> Result<bool, String> {
    println!();
    let name = session.ask_text(&session.t("a_name_for_your_calendar", &[]), &session.t("personal", &[]));
    let safe_character =
        |character: char| if character.is_alphanumeric() || character == '_' { character } else { '-' };
    let folder: String = name.to_lowercase().chars().map(safe_character).collect();
    let folder = crate::calendars_folder(&session.settings).join(folder.trim_matches('-'));
    let folder_text = folder.display().to_string();
    println!("\n{}", session.t("a_calendar_folder_khal_and_the", &[("folder", folder_text.into())]));
    if session.is_dry_run {
        session.print_text("dry_run_not_made");
        return Ok(true);
    }
    let result = fs::create_dir_all(&folder).and_then(|()| fs::write(folder.join("displayname"), &name));
    result.map_err(|e| format!("{}: {e}", folder.display()))?;
    Ok(true)
}

// ── in step ──

/// Runs the first sync. Returns whether the calendars are on this computer now.
fn run_first_sync(session: &SetupSession) -> bool {
    println!();
    session.print_text("the_first_sync_vdirsyncer_finds_your");
    if !session.is_dry_run && !session.ask_yes_no(&session.t("sync_now", &[])) {
        let commands = "vdirsyncer discover && vdirsyncer metasync && vdirsyncer sync";
        println!("  {}", session.t("later", &[("commands", commands.into())]));
        return false;
    }
    let is_synced = ["discover", "metasync", "sync"].iter().all(|step| session.run(&["vdirsyncer", step]));
    if !is_synced {
        println!("  {}", session.t("that_didn_t_work_the_message", &[]));
    }
    is_synced
}

fn enable_sync_timer(session: &SetupSession) {
    println!();
    if run_succeeds(&["systemctl", "--user", "is-enabled", "--quiet", SYNC_TIMER]) {
        session.print_text("vdirsyncer_timer_syncs_every_15_minutes");
    } else if session.is_dry_run || session.ask_yes_no(&session.t("sync_every_15_minutes_from_now", &[])) {
        session.run(&["systemctl", "--user", "enable", "--now", SYNC_TIMER]);
    }
}

/// Shows which calendars khal finds.
fn show_found_calendars(session: &SetupSession) {
    let Ok(output) = Command::new("khal").arg("printcalendars").stdin(Stdio::null()).output() else { return };
    let text = String::from_utf8_lossy(&output.stdout);
    let calendars: Vec<_> = text.lines().filter(|line| !line.trim().is_empty()).collect();
    let problem = String::from_utf8_lossy(&output.stderr).trim().to_owned();
    println!();
    if output.status.success() && !calendars.is_empty() {
        let values = [("count", calendars.len().into()), ("calendars", calendars.join(", ").into())];
        println!("{}", session.t("khal_sees_calendars_the_pill_shows", &values));
    } else if problem.is_empty() {
        session.print_text("khal_sees_no_calendars_yet_without_reason");
    } else {
        println!("{}", session.t("khal_sees_no_calendars_yet", &[("problem", problem.into())]));
    }
}

// ── the rest ──

/// Shows the text of a file, and writes it if the user agrees. A file that already exists is first copied to
/// one beside it. Returns false if the user said no.
fn write_config(session: &SetupSession, path: &Path, text: &str, permissions: u32) -> Result<bool, String> {
    println!("\n{}:", path.display());
    text.lines().for_each(|line| println!("  {line}"));
    if session.is_dry_run {
        session.print_text("dry_run_not_written");
        return Ok(true);
    }
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let already_exists = path.exists();
    let question_key = if already_exists { "update_a_copy_of_it_is" } else { "make" };
    if !session.ask_yes_no(&session.t(question_key, &[("name", name.as_ref().into())])) {
        return Ok(false);
    }
    let backup_path = path.with_extension("before-ostrobar");
    let write_file = || {
        if already_exists {
            fs::copy(path, &backup_path)?;
            let backup_text = backup_path.display().to_string();
            println!("  {}", session.t("the_old_one_is_in", &[("backup", backup_text.into())]));
        }
        fs::create_dir_all(path.parent().unwrap_or(path))?;
        let mut file =
            fs::OpenOptions::new().write(true).create(true).truncate(true).mode(permissions).open(path)?;
        file.set_permissions(fs::Permissions::from_mode(permissions))?;
        std::io::Write::write_all(&mut file, text.as_bytes())
    };
    write_file().map(|()| true).map_err(|e: std::io::Error| format!("{}: {e}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn khal_gets_its_dates() {
        let old_config =
            "[calendars]\n[[home]]\npath = ~/c\n\n[locale]\n  dateformat = %d.%m.\nfirstweekday = 6\n";
        let new_config = set_date_formats(old_config);
        assert!(
            new_config.contains("  dateformat = %Y-%m-%d\n") && !new_config.contains("%d.%m."),
            "{new_config}"
        );
        assert!(
            new_config.contains("longdateformat = %Y-%m-%d\n") && new_config.contains("firstweekday = 6\n"),
            "{new_config}"
        );
        assert_eq!(new_config.matches("[locale]").count(), 1);
        assert_eq!(set_date_formats(&new_config), new_config);
        assert!(set_date_formats("[calendars]\n").ends_with("dateformat = %Y-%m-%d\n"));
        // A new config already has everything it needs.
        assert_eq!(set_date_formats(&new_khal_config("~/c")), new_khal_config("~/c"));
    }
}
