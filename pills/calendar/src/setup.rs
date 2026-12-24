//! The calendar's set-up. It makes khal's config, asks where the calendars come from, and makes vdirsyncer
//! sync them.

use crate::change;
use ostrobar_pill::{
    is_installed, keyring,
    setup::{SetUp, Terminal},
    succeeds, text_setting,
    web::{self, Request, RequestError},
};
use std::{
    fs,
    os::unix::fs::{OpenOptionsExt, PermissionsExt},
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

pub const SET_UP: SetUp = SetUp { status, choose, undo: None };

/// The name of the service that the password is saved under in the keyring. The name can't change: users have
/// passwords saved under it.
const SERVICE: &str = "ostrobar-calendar";
const GOOGLE: &str = "google-client";
const GOOGLES_LOGIN: &str = "python-aiohttp-oauthlib";
const TIMER: &str = "vdirsyncer.timer";
/// The date formats that khal must use, because the pill gives khal its dates that way.
const DATES: [(&str, &str); 5] = [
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
const PROPFIND: &str = "<?xml version=\"1.0\"?><d:propfind xmlns:d=\"DAV:\"><d:prop><d:current-user-principal/></d:prop></d:propfind>";

/// Where the calendars come from.
enum Source {
    /// A vdirsyncer config that already existed.
    There,
    New,
    Here,
}

fn khals(terminal: &Terminal) -> PathBuf {
    terminal.folders.configs().join("khal/config")
}

/// The folder for the calendars, as it is written in the setting. It can start with "~/".
fn folder(terminal: &Terminal) -> &str {
    text_setting(&terminal.settings, "folder").trim_end_matches('/')
}

fn status(terminal: &Terminal) -> Option<String> {
    if !khals(terminal).exists() {
        return None;
    }
    if let Ok(text) = fs::read_to_string(change::vdirsyncers_config()) {
        let pairs = pairs(&text, terminal, "no_pairs_2");
        return Some(terminal.t("khal_and_vdirsyncer", &[("pairs", pairs.into())]));
    }
    let all = fs::read_dir(crate::folder(&terminal.settings)).into_iter().flatten().flatten();
    let count = all.filter(|entry| entry.path().is_dir()).count();
    (count > 0).then(|| terminal.t("khal_calendars_on_this_computer", &[("count", count.into())]))
}

/// Returns the names of the pairs in a vdirsyncer config, or the text `none` if there aren't any.
fn pairs(text: &str, terminal: &Terminal, none: &str) -> String {
    let name = |line: &str| Some(line.trim().strip_prefix("[pair ")?.split(']').next()?.trim().to_owned());
    let all: Vec<_> = text.lines().filter_map(name).collect();
    if all.is_empty() { terminal.t(none, &[]) } else { all.join(", ") }
}

fn choose(terminal: &mut Terminal) -> Result<(), String> {
    terminal.say("calendar_your_calendars_synced_by_vdirsyncer");
    if !is_installed("khal") {
        return Err(terminal.t("khal_isn_t_installed_pacman_s", &[]));
    }
    if !khals_config(terminal)? {
        return Ok(());
    }
    match source(terminal)? {
        None => {
            terminal.say("nothing_more_set_up_run_this");
            return Ok(());
        }
        Some(Source::There) => keep_in_step(terminal),
        Some(Source::New) if first_sync(terminal) => keep_in_step(terminal),
        Some(Source::New | Source::Here) => {}
    }
    look(terminal);
    Ok(())
}

// ── khal ──

/// Makes sure that khal's config works with the pill. Returns false if the user said no to that.
fn khals_config(terminal: &Terminal) -> Result<bool, String> {
    let path = khals(terminal);
    let Ok(text) = fs::read_to_string(&path) else {
        println!();
        terminal.say("khal_has_no_config_yet_one");
        return write(terminal, &path, &khal_anew(folder(terminal)), 0o644);
    };
    let shown = path.display().to_string();
    let khal = || ("khal", shown.as_str().into());
    let has = |key: &str| text.lines().find_map(|line| setting(line, key));
    if DATES[..2].iter().all(|(key, value)| has(key) == Some(value)) {
        println!("\n{}", terminal.t("khal_s_config_dates_as_yyyy", &[khal()]));
        return Ok(true);
    }
    let now = has("dateformat").map_or_else(|| terminal.t("your_language_does", &[]), Into::into);
    println!("\n{}", terminal.t("khal_s_config_writes_dates_as", &[khal(), ("dateformat", now.into())]));
    terminal.say("hands_khal_dates_as_yyyy_mm");
    write(terminal, &path, &with_dates(&text), 0o644)
}

fn khal_anew(folder: &str) -> String {
    let dates: String = DATES.iter().map(|(key, value)| format!("{key} = {value}\n")).collect();
    format!(
        "# khal: the calendars the ostrobar calendar pill shows (made by its set-up)\n[calendars]\n[[calendars]]\n\
         path = {folder}/*\ntype = discover\n\n[locale]\n# dates as YYYY-MM-DD: the calendar pill hands khal dates that way\n\
         {dates}firstweekday = 0\nweeknumbers = left\n"
    )
}

/// Returns the value if the line is this setting.
fn setting<'a>(line: &'a str, key: &str) -> Option<&'a str> {
    let (name, value) = line.split_once('=')?;
    (name.trim() == key).then(|| value.trim())
}

/// Changes the date settings where they are. Those that are missing are added first in `[locale]`.
fn with_dates(text: &str) -> String {
    let mut lines: Vec<String> = text.lines().map(Into::into).collect();
    for (key, value) in DATES {
        if let Some(line) = lines.iter_mut().find(|line| setting(line, key).is_some()) {
            let indent = line.len() - line.trim_start().len();
            *line = format!("{}{key} = {value}", &line[..indent]);
            continue;
        }
        let at = lines.iter().position(|line| line.trim() == "[locale]").unwrap_or_else(|| {
            lines.extend([String::new(), "[locale]".into()]);
            lines.len() - 1
        });
        lines.insert(at + 1, format!("{key} = {value}"));
    }
    lines.join("\n") + "\n"
}

// ── where they come from ──

fn source(terminal: &Terminal) -> Result<Option<Source>, String> {
    let path = change::vdirsyncers_config();
    if let Ok(text) = fs::read_to_string(&path) {
        let pairs = pairs(&text, terminal, "no_pairs");
        let values = [("vdir", path.display().to_string().into()), ("pairs", pairs.into())];
        println!("\n{}", terminal.t("vdirsyncer_is_set_up_already_it", &values));
        return Ok(Some(Source::There));
    }
    println!();
    terminal.say("where_do_your_calendars_come_from");
    let ways = [
        terminal.t("an_online_calendar_over_caldav_nextcloud", &[]),
        "Google Calendar".into(),
        terminal.t("only_this_computer_no_syncing", &[]),
    ];
    Ok(match terminal.ask_choice(&terminal.t("a_number_enter_stop_here", &[]), &ways) {
        Some(0) => caldav(terminal)?.then_some(Source::New),
        Some(1) => google(terminal)?.then_some(Source::New),
        Some(_) => here(terminal)?.then_some(Source::Here),
        None => None,
    })
}

fn caldav(terminal: &Terminal) -> Result<bool, String> {
    if !keyring::is_there() {
        println!();
        terminal.say("no_secret_service_is_running_so");
        for way in
            ["keepassxc_tools_settings_secret_service_integration", "gnome_keyring_pacman_s_gnome_keyring"]
        {
            println!("  {}", terminal.t(way, &[]));
        }
        terminal.say("then_run_this_again");
        return Ok(false);
    }
    println!();
    terminal.say("which_server");
    let mut all: Vec<_> = SERVERS.iter().map(|(name, _, note)| noted(terminal, name, note)).collect();
    all.push(noted(terminal, &terminal.t("another", &[]), "the_caldav_address_your_provider_gives"));
    let Some(chosen) = terminal.ask_choice(&terminal.t("a_number", &[]), &all) else { return Ok(false) };
    let known = SERVERS.get(chosen).map_or("", |(_, address, _)| address);
    let address = match known {
        "" => terminal.ask_text(&terminal.t("the_address", &[]), ""),
        like if like.contains('<') => {
            terminal.ask_text(&terminal.t("the_address_like", &[("url", like.into())]), "")
        }
        known => terminal.ask_text(&terminal.t("the_address", &[]), known),
    };
    let user = terminal.ask_text(&terminal.t("your_user_name_often_your_email", &[]), "");
    if !address.starts_with("https://") || user.is_empty() {
        println!("  {}", terminal.t("an_https_address_and_a_user", &[]));
        return Ok(false);
    }
    if terminal.is_dry_run {
        terminal.say("dry_run_no_password_asked_for");
    } else if !password(terminal, &address, &user) {
        return Ok(false);
    }
    let remote = format!(
        "type = \"caldav\"\nurl = {}\nusername = {}\npassword.fetch = {}\n",
        quoted(&address),
        quoted(&user),
        fetched(&user)
    );
    vdirsyncers_config(terminal, &remote)
}

fn noted(terminal: &Terminal, name: &str, note: &str) -> String {
    if note.is_empty() { name.into() } else { format!("{name}  ({})", terminal.t(note, &[])) }
}

/// Asks for the password, tries it and saves it in the keyring. Returns false if it wasn't saved.
fn password(terminal: &Terminal, address: &str, user: &str) -> bool {
    for _ in 0..3 {
        let password = terminal.ask_secret(&terminal.t("the_password_not_shown_enter_to", &[]));
        if password.is_empty() {
            return false;
        }
        match takes(address, user, &password) {
            Ok(()) => {
                let label = format!("Calendar {user} (ostrobar)");
                return kept(terminal, user, &label, &password, Some("it_works_and_the_password_is"));
            }
            Err(why) => println!("  {}", terminal.t("that_didn_t_work", &[("why", why.into())])),
        }
    }
    false
}

/// Checks whether the server accepts the user and the password. It asks what every `CalDAV` program asks
/// first.
fn takes(address: &str, user: &str, password: &str) -> Result<(), String> {
    let request = Request {
        address: address.into(),
        headers: vec!["Depth: 0".into(), "Content-Type: application/xml".into()],
        body: Some(PROPFIND.into()),
        method: "PROPFIND".into(),
        login: Some((user.into(), password.into())),
    };
    match web::send(&request, &web::user_agent("calendar")) {
        // The server has moved the calendar to another address. It accepted the user, and vdirsyncer follows
        // the new address.
        Ok(_) | Err(RequestError::ErrorStatus { status: 301 | 302 | 307 | 308, .. }) => Ok(()),
        Err(trouble) => Err(trouble.to_string()),
    }
}

fn kept(terminal: &Terminal, account: &str, label: &str, secret: &str, done: Option<&str>) -> bool {
    let kept = keyring::store(SERVICE, account, label, secret, keyring::UNLOCKED_WITHIN).is_ok();
    let says = if kept { done } else { Some("the_secret_service_didn_t_take") };
    says.iter().for_each(|says| println!("  {}", terminal.t(says, &[])));
    kept
}

fn google(terminal: &Terminal) -> Result<bool, String> {
    println!();
    terminal.say("google_wants_every_app_that_reads");
    terminal.say("free_a_few_minutes");
    let steps = [
        "console_cloud_google_com_a_new",
        "apis_services_library_google_calendar_api",
        "oauth_consent_screen_external_add_your",
        "credentials_create_credentials_oauth_client_id",
        "copy_its_client_id_and_client",
    ];
    for (n, step) in steps.iter().enumerate() {
        println!("  {}. {}", n + 1, terminal.t(step, &[]));
    }
    terminal.say("vdirsyncer_then_opens_google_in_your");
    if is_installed("pacman") && !succeeds(&["pacman", "-T", GOOGLES_LOGIN]) {
        println!();
        terminal.say("vdirsyncer_needs_python_aiohttp_oauthlib_for");
        if !terminal.run(&["sudo", "pacman", "-S", "--needed", GOOGLES_LOGIN]) {
            return Ok(false);
        }
    }
    if !keyring::is_there() {
        println!();
        terminal.say("no_secret_service_is_running_to");
        terminal.say("integration_or_gnome_keyring_then_run");
        return Ok(false);
    }
    println!();
    let id = terminal.ask_text(&terminal.t("the_client_id", &[]), "");
    if id.is_empty() {
        return Ok(false);
    }
    if terminal.is_dry_run {
        terminal.say("dry_run_no_secret_asked_for");
    } else {
        let secret = terminal.ask_secret(&terminal.t("the_client_secret_not_shown", &[]));
        if secret.is_empty() || !kept(terminal, GOOGLE, "Google calendar client (ostrobar)", &secret, None) {
            return Ok(false);
        }
    }
    let remote = format!(
        "type = \"google_calendar\"\ntoken_file = \"~/.local/share/vdirsyncer/google-token\"\nclient_id = {}\n\
         client_secret.fetch = {}\n",
        quoted(&id),
        fetched(GOOGLE)
    );
    vdirsyncers_config(terminal, &remote)
}

/// Writes a text as JSON, which is what vdirsyncer's config uses.
fn quoted(text: &str) -> String {
    serde_json::Value::from(text).to_string()
}

/// Returns the setting that makes vdirsyncer read a secret from the keyring, so that the secret itself is
/// never in the file.
fn fetched(account: &str) -> String {
    serde_json::json!(["command", "secret-tool", "lookup", "service", SERVICE, "account", account])
        .to_string()
}

fn vdirsyncers_config(terminal: &Terminal, remote: &str) -> Result<bool, String> {
    let folder = folder(terminal);
    let text = format!(
        "# vdirsyncer: your calendars, synced into {folder} (made by the set-up of ostrobar's calendar).\n\
         # {TIMER} runs `vdirsyncer sync` every 15 minutes.\n[general]\nstatus_path = \"~/.local/share/vdirsyncer/status/\"\n\n\
         [pair calendar]\na = \"calendar_remote\"\nb = \"calendar_local\"\ncollections = [\"from a\"]\n\
         metadata = [\"color\", \"displayname\"]\nconflict_resolution = \"a wins\"\n\n[storage calendar_remote]\n{remote}\n\
         [storage calendar_local]\ntype = \"filesystem\"\npath = {}\nfileext = \".ics\"\n",
        quoted(&format!("{folder}/"))
    );
    write(terminal, &change::vdirsyncers_config(), &text, 0o600)
}

fn here(terminal: &Terminal) -> Result<bool, String> {
    println!();
    let name = terminal.ask_text(&terminal.t("a_name_for_your_calendar", &[]), &terminal.t("personal", &[]));
    let plain = |c: char| if c.is_alphanumeric() || c == '_' { c } else { '-' };
    let folder: String = name.to_lowercase().chars().map(plain).collect();
    let folder = crate::folder(&terminal.settings).join(folder.trim_matches('-'));
    let shown = folder.display().to_string();
    println!("\n{}", terminal.t("a_calendar_folder_khal_and_the", &[("folder", shown.into())]));
    if terminal.is_dry_run {
        terminal.say("dry_run_not_made");
        return Ok(true);
    }
    let made = fs::create_dir_all(&folder).and_then(|()| fs::write(folder.join("displayname"), &name));
    made.map_err(|e| format!("{}: {e}", folder.display()))?;
    Ok(true)
}

// ── in step ──

/// Runs the first sync. Returns whether the calendars are on this computer now.
fn first_sync(terminal: &Terminal) -> bool {
    println!();
    terminal.say("the_first_sync_vdirsyncer_finds_your");
    if !terminal.is_dry_run && !terminal.ask_yes_no(&terminal.t("sync_now", &[])) {
        let later = "vdirsyncer discover && vdirsyncer metasync && vdirsyncer sync";
        println!("  {}", terminal.t("later", &[("discover", later.into())]));
        return false;
    }
    let done = ["discover", "metasync", "sync"].iter().all(|step| terminal.run(&["vdirsyncer", step]));
    if !done {
        println!("  {}", terminal.t("that_didn_t_work_the_message", &[]));
    }
    done
}

fn keep_in_step(terminal: &Terminal) {
    println!();
    if succeeds(&["systemctl", "--user", "is-enabled", "--quiet", TIMER]) {
        terminal.say("vdirsyncer_timer_syncs_every_15_minutes");
    } else if terminal.is_dry_run || terminal.ask_yes_no(&terminal.t("sync_every_15_minutes_from_now", &[])) {
        terminal.run(&["systemctl", "--user", "enable", "--now", TIMER]);
    }
}

/// Shows which calendars khal finds.
fn look(terminal: &Terminal) {
    let Ok(said) = Command::new("khal").arg("printcalendars").stdin(Stdio::null()).output() else { return };
    let text = String::from_utf8_lossy(&said.stdout);
    let all: Vec<_> = text.lines().filter(|line| !line.trim().is_empty()).collect();
    let why = String::from_utf8_lossy(&said.stderr).trim().to_owned();
    println!();
    if said.status.success() && !all.is_empty() {
        let values = [("count", all.len().into()), ("calendars", all.join(", ").into())];
        println!("{}", terminal.t("khal_sees_calendars_the_pill_shows", &values));
    } else if why.is_empty() {
        terminal.say("khal_sees_no_calendars_yet_2");
    } else {
        println!("{}", terminal.t("khal_sees_no_calendars_yet", &[("strip", why.into())]));
    }
}

// ── the rest ──

/// Shows the text of a file, and writes it if the user agrees. A file that already exists is first copied to
/// one beside it. Returns false if the user said no.
fn write(terminal: &Terminal, path: &Path, text: &str, mode: u32) -> Result<bool, String> {
    println!("\n{}:", path.display());
    text.lines().for_each(|line| println!("  {line}"));
    if terminal.is_dry_run {
        terminal.say("dry_run_not_written");
        return Ok(true);
    }
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let is_there = path.exists();
    let question = if is_there { "update_a_copy_of_it_is" } else { "make" };
    if !terminal.ask_yes_no(&terminal.t(question, &[("name", name.as_ref().into())])) {
        return Ok(false);
    }
    let copy = path.with_extension("before-ostrobar");
    let put = || {
        if is_there {
            fs::copy(path, &copy)?;
            let said = copy.display().to_string();
            println!("  {}", terminal.t("the_old_one_is_in", &[("backup", said.into())]));
        }
        fs::create_dir_all(path.parent().unwrap_or(path))?;
        let mut file =
            fs::OpenOptions::new().write(true).create(true).truncate(true).mode(mode).open(path)?;
        file.set_permissions(fs::Permissions::from_mode(mode))?;
        std::io::Write::write_all(&mut file, text.as_bytes())
    };
    put().map(|()| true).map_err(|e: std::io::Error| format!("{}: {e}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn khal_gets_its_dates() {
        let own = "[calendars]\n[[home]]\npath = ~/c\n\n[locale]\n  dateformat = %d.%m.\nfirstweekday = 6\n";
        let new = with_dates(own);
        assert!(new.contains("  dateformat = %Y-%m-%d\n") && !new.contains("%d.%m."), "{new}");
        assert!(new.contains("longdateformat = %Y-%m-%d\n") && new.contains("firstweekday = 6\n"), "{new}");
        assert_eq!(new.matches("[locale]").count(), 1);
        assert_eq!(with_dates(&new), new);
        assert!(with_dates("[calendars]\n").ends_with("dateformat = %Y-%m-%d\n"));
        // A new config already has everything it needs.
        assert_eq!(with_dates(&khal_anew("~/c")), khal_anew("~/c"));
    }
}
