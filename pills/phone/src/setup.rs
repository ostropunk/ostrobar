//! The phone's setup. It pairs a phone through KDE Connect, lets the user choose if there are several, and
//! checks what the phone allows.

use crate::connect::{self, about, devices};
use ostrobar_pill::{
    is_installed,
    setup::{SetUp, Terminal},
    succeeds, text_setting,
};
use std::{env, thread, time::Duration};

pub const SET_UP: SetUp = SetUp { status, choose, undo: None };

const SECOND: Duration = Duration::from_secs(1);
/// How long to search for devices, in seconds.
const LOOKING: u32 = 4;
/// How long the user has to accept the pairing on the phone, in seconds.
const ACCEPTING: u32 = 60;
/// The KDE Connect plugins that the pill uses, and the keys of the texts that say what each is for.
const PARTS: [(&str, &str); 6] = [
    ("kdeconnect_battery", "battery_battery_report"),
    ("kdeconnect_findmyphone", "ringing_it_ring_my_phone"),
    ("kdeconnect_share", "sending_it_files_share_and_receive"),
    ("kdeconnect_clipboard", "the_clipboard_clipboard_sync"),
    ("kdeconnect_sms", "sms_sms_android_permission_sms"),
    ("kdeconnect_contacts", "names_in_sms_contacts_synchronizer_android"),
];
/// The firewalls that are known, and the commands that let KDE Connect through each of them.
const FIREWALLS: [(&str, &str); 2] = [
    ("ufw", "sudo ufw allow 1714:1764/udp; sudo ufw allow 1714:1764/tcp"),
    ("firewalld", "sudo firewall-cmd --permanent --add-service=kdeconnect; sudo firewall-cmd --reload"),
];

struct Device {
    id: String,
    name: String,
    kind: String,
    paired: bool,
    reachable: bool,
}

impl Device {
    fn new(id: String) -> Self {
        let text =
            |property: &str| about(&id, "", |its| its.get(property)).ok().and_then(|v| v.get::<String>());
        let is = |property: &str| property_is(&id, property);
        Self {
            name: text("name").unwrap_or_else(|| id.clone()),
            kind: text("type").unwrap_or_default(),
            paired: is("isPaired"),
            reachable: is("isReachable"),
            id,
        }
    }

    fn is_phone(&self) -> bool {
        self.kind.contains("phone")
    }

    fn label(&self, terminal: &Terminal) -> String {
        let t = |key: &str| terminal.t(key, &[]);
        let kind = if self.kind.is_empty() { t("device") } else { self.kind.clone() };
        let reachable = t(if self.reachable { "reachable" } else { "not_reachable_now" });
        format!("{} ({kind}, {reachable})  {}", self.name, self.id)
    }
}

fn property_is(id: &str, property: &str) -> bool {
    about(id, "", |its| its.get(property)).ok().and_then(|is| is.get()).unwrap_or(false)
}

fn all(only_paired: bool) -> Result<Vec<Device>, String> {
    Ok(devices(only_paired)?.into_iter().map(Device::new).collect())
}

fn status(terminal: &Terminal) -> Option<String> {
    let paired = all(true).ok()?;
    let phone = paired.iter().find(|one| one.is_phone()).or_else(|| paired.first())?;
    let mut says = terminal.t("paired_2", &[("name", phone.name.as_str().into())]);
    if paired.len() > 1 {
        says = format!("{says} {}", terminal.t("and_more", &[("paired", (paired.len() - 1).into())]));
    }
    Some(says)
}

fn choose(terminal: &mut Terminal) -> Result<(), String> {
    terminal.say("phone_the_phone_kde_connect_pairs");
    if !is_installed("kdeconnect-cli") {
        return Err(terminal.t("kde_connect_isn_t_installed_pacman", &[]));
    }
    // D-Bus starts KDE Connect when it is needed, but not on a text console.
    let mut paired = all(true).map_err(|_| {
        if ["WAYLAND_DISPLAY", "DISPLAY"].iter().all(|name| env::var_os(name).is_none()) {
            return terminal.t("kde_connect_starts_with_your_desktop", &[])
                + "\n  ostrobar setup --pill phone";
        }
        let start = "hl.exec_cmd(\"kdeconnectd\")";
        let again = terminal.t("and_run_this_again", &[("kdeconnectd", start.into())]);
        format!("{}\n  {again}", terminal.t("kde_connect_s_daemon_doesn_t", &[]))
    })?;
    if paired.is_empty() {
        let Some(one) = pair(terminal) else { return Ok(()) };
        paired.push(one);
    }
    let setting = text_setting(&terminal.settings, "device").to_owned();
    if !setting.is_empty() && !paired.iter().any(|one| one.id == setting) {
        let values = [("setting", setting.as_str().into())];
        println!("\n{}", terminal.t("config_json_names_the_device_which", &values));
    }
    let first = paired.iter().position(Device::is_phone);
    let chosen = if paired.len() == 1 && first.is_some() {
        println!("\n{}", terminal.t("the_phone", &[("label", paired[0].label(terminal).into())]));
        0
    } else {
        let now = paired.iter().position(|one| one.id == setting);
        let Some(chosen) = which(terminal, &paired, now) else { return Ok(()) };
        chosen
    };
    // If the choice is the phone that the pill would take anyway, the setting is left empty.
    let wanted = if Some(chosen) == first { "" } else { &paired[chosen].id };
    if wanted != setting {
        terminal.change_setting("device", Some(wanted).filter(|id| !id.is_empty()).map(Into::into));
    }
    parts(terminal, &paired[chosen]);
    Ok(())
}

/// Asks which device to use. If the user just presses Enter, the current one is kept.
fn which(terminal: &Terminal, paired: &[Device], now: Option<usize>) -> Option<usize> {
    println!();
    terminal.say("the_paired_devices");
    let mark = |n: usize| if Some(n) == now { "→ " } else { "" };
    let lines: Vec<_> =
        paired.iter().enumerate().map(|(n, one)| format!("{}{}", mark(n), one.label(terminal))).collect();
    let question =
        if now.is_some() { "which_one_should_the_pill_use" } else { "which_one_should_the_pill_use_2" };
    terminal.ask_choice(&terminal.t(question, &[]), &lines).or(now)
}

/// Tells what is needed for pairing, and pairs a device that is nearby. Returns None if no device was paired.
fn pair(terminal: &Terminal) -> Option<Device> {
    println!();
    terminal.say("no_phone_is_paired_yet_what");
    for needs in ["the_kde_connect_app_on_the", "on_the_same_network_as_this"] {
        println!("  - {}", terminal.t(needs, &[]));
    }
    for (firewall, opens) in FIREWALLS {
        if succeeds(&["systemctl", "is-active", "--quiet", firewall]) {
            let says = terminal.t("runs_here_let_kde_connect_through", &[("fw", firewall.into())]);
            println!("  - {says}\n      {opens}");
        }
    }
    if let Err(e) = connect::search() {
        eprintln!("{e}");
    }
    println!();
    terminal.say("looking_for_devices");
    thread::sleep(SECOND * LOOKING);
    let mut near: Vec<_> = all(false).ok()?.into_iter().filter(|one| one.reachable && !one.paired).collect();
    if near.is_empty() {
        terminal.say("none_to_pair_with_open_the");
        return None;
    }
    let lines: Vec<_> = near.iter().map(|one| one.label(terminal)).collect();
    let mut one =
        near.swap_remove(terminal.ask_choice(&terminal.t("pair_with_which_a_number_enter", &[]), &lines)?);
    if terminal.is_dry_run {
        terminal.say("dry_run_no_pairing_asked_for");
        return None;
    }
    if let Err(e) = about(&one.id, "", |its| its.call("requestPairing", None)) {
        eprintln!("{e}");
        return None;
    }
    let key = about(&one.id, "", |its| its.get("verificationKey")).ok().and_then(|key| key.get::<String>());
    match key.filter(|key| !key.is_empty()) {
        Some(key) => println!("{}", terminal.t("accept_it_on_the_phone_it", &[("key", key.into())])),
        None => terminal.say("accept_it_on_the_phone_waiting"),
    }
    for _ in 0..ACCEPTING {
        thread::sleep(SECOND);
        if property_is(&one.id, "isPaired") {
            terminal.say("paired");
            one.paired = true;
            return Some(one);
        }
    }
    _ = about(&one.id, "", |its| its.call("cancelPairing", None));
    terminal.say("not_accepted_in_time_run_this");
    None
}

fn parts(terminal: &Terminal, phone: &Device) {
    let name = || [("name", phone.name.as_str().into())];
    println!();
    if !phone.reachable {
        println!("{}", terminal.t("isn_t_reachable_now_so_what", &name()));
        return;
    }
    let loaded = about(&phone.id, "", |its| its.call("loadedPlugins", None)).ok();
    let loaded = loaded.and_then(|all| all.try_child_get::<Vec<String>>(0).ok()?).unwrap_or_default();
    let missing: Vec<_> = PARTS.iter().filter(|(part, _)| !loaded.iter().any(|one| one == part)).collect();
    if missing.is_empty() {
        println!("{}", terminal.t("lets_everything_the_pill_uses_through", &name()));
        return;
    }
    println!("{}", terminal.t("on_these_are_off_kde_connect", &name()));
    missing.iter().for_each(|(_, what)| println!("  - {}", terminal.t(what, &[])));
    terminal.say("the_rest_of_the_pill_works");
}
