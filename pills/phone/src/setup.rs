//! The phone's setup. It pairs a phone through KDE Connect, lets the user choose if there are several, and
//! checks what the phone allows.

use crate::connect::{self, device_ids, with_object};
use ostrobar_pill::{
    is_installed, run_succeeds,
    setup::{SetupSteps, Terminal},
    text_setting,
};
use std::{env, thread, time::Duration};

pub const SET_UP: SetupSteps = SetupSteps { status, run: choose, undo: None };

const SECOND: Duration = Duration::from_secs(1);
/// How long to search for devices, in seconds.
const SEARCH_SECONDS: u32 = 4;
/// How long the user has to accept the pairing on the phone, in seconds.
const ACCEPT_TIME_LIMIT_SECONDS: u32 = 60;
/// The KDE Connect plugins that the pill uses, and the keys of the texts that say what each is for.
const PLUGINS: [(&str, &str); 6] = [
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
    is_paired: bool,
    is_reachable: bool,
}

impl Device {
    fn new(id: String) -> Self {
        let text_property = |property: &str| {
            with_object(&id, "", |object| object.read_property(property))
                .ok()
                .and_then(|value| value.get::<String>())
        };
        let is_true = |property: &str| is_property_true(&id, property);
        Self {
            name: text_property("name").unwrap_or_else(|| id.clone()),
            kind: text_property("type").unwrap_or_default(),
            is_paired: is_true("isPaired"),
            is_reachable: is_true("isReachable"),
            id,
        }
    }

    fn is_phone(&self) -> bool {
        self.kind.contains("phone")
    }

    fn label(&self, terminal: &Terminal) -> String {
        let t = |key: &str| terminal.t(key, &[]);
        let kind = if self.kind.is_empty() { t("device") } else { self.kind.clone() };
        let reachable_text = t(if self.is_reachable { "reachable" } else { "not_reachable_now" });
        format!("{} ({kind}, {reachable_text})  {}", self.name, self.id)
    }
}

fn is_property_true(id: &str, property: &str) -> bool {
    with_object(id, "", |object| object.read_property(property))
        .ok()
        .and_then(|value| value.get())
        .unwrap_or(false)
}

fn read_devices(only_paired: bool) -> Result<Vec<Device>, String> {
    Ok(device_ids(only_paired)?.into_iter().map(Device::new).collect())
}

fn status(terminal: &Terminal) -> Option<String> {
    let paired_devices = read_devices(true).ok()?;
    let phone = paired_devices.iter().find(|device| device.is_phone()).or_else(|| paired_devices.first())?;
    let mut status_text = terminal.t("paired_2", &[("name", phone.name.as_str().into())]);
    if paired_devices.len() > 1 {
        status_text = format!(
            "{status_text} {}",
            terminal.t("and_more", &[("paired", (paired_devices.len() - 1).into())])
        );
    }
    Some(status_text)
}

fn choose(terminal: &mut Terminal) -> Result<(), String> {
    terminal.print_text("phone_the_phone_kde_connect_pairs");
    if !is_installed("kdeconnect-cli") {
        return Err(terminal.t("kde_connect_isn_t_installed_pacman", &[]));
    }
    // D-Bus starts KDE Connect when it is needed, but not on a text console.
    let mut paired_devices = read_devices(true).map_err(|_| {
        if ["WAYLAND_DISPLAY", "DISPLAY"].iter().all(|variable| env::var_os(variable).is_none()) {
            return terminal.t("kde_connect_starts_with_your_desktop", &[])
                + "\n  ostrobar setup --pill phone";
        }
        let start_command = "hl.exec_cmd(\"kdeconnectd\")";
        let instruction = terminal.t("and_run_this_again", &[("kdeconnectd", start_command.into())]);
        format!("{}\n  {instruction}", terminal.t("kde_connect_s_daemon_doesn_t", &[]))
    })?;
    if paired_devices.is_empty() {
        let Some(device) = pair_device(terminal) else { return Ok(()) };
        paired_devices.push(device);
    }
    let setting = text_setting(&terminal.settings, "device").to_owned();
    if !setting.is_empty() && !paired_devices.iter().any(|device| device.id == setting) {
        let values = [("setting", setting.as_str().into())];
        println!("\n{}", terminal.t("config_json_names_the_device_which", &values));
    }
    let first_phone = paired_devices.iter().position(Device::is_phone);
    let chosen_index = if paired_devices.len() == 1 && first_phone.is_some() {
        println!("\n{}", terminal.t("the_phone", &[("label", paired_devices[0].label(terminal).into())]));
        0
    } else {
        let current_index = paired_devices.iter().position(|device| device.id == setting);
        let Some(new_index) = ask_which_device(terminal, &paired_devices, current_index) else {
            return Ok(());
        };
        new_index
    };
    // If the choice is the phone that the pill would take anyway, the setting is left empty.
    let new_setting = if Some(chosen_index) == first_phone { "" } else { &paired_devices[chosen_index].id };
    if new_setting != setting {
        terminal.change_setting("device", Some(new_setting).filter(|id| !id.is_empty()).map(Into::into));
    }
    report_missing_plugins(terminal, &paired_devices[chosen_index]);
    Ok(())
}

/// Asks which device to use. If the user just presses Enter, the current one is kept.
fn ask_which_device(
    terminal: &Terminal,
    paired_devices: &[Device],
    current_index: Option<usize>,
) -> Option<usize> {
    println!();
    terminal.print_text("the_paired_devices");
    let mark = |index: usize| if Some(index) == current_index { "→ " } else { "" };
    let labels: Vec<_> = paired_devices
        .iter()
        .enumerate()
        .map(|(index, device)| format!("{}{}", mark(index), device.label(terminal)))
        .collect();
    let question = if current_index.is_some() {
        "which_one_should_the_pill_use"
    } else {
        "which_one_should_the_pill_use_2"
    };
    terminal.ask_choice(&terminal.t(question, &[]), &labels).or(current_index)
}

/// Tells what is needed for pairing, and pairs a device that is nearby. Returns None if no device was paired.
fn pair_device(terminal: &Terminal) -> Option<Device> {
    println!();
    terminal.print_text("no_phone_is_paired_yet_what");
    for requirement_key in ["the_kde_connect_app_on_the", "on_the_same_network_as_this"] {
        println!("  - {}", terminal.t(requirement_key, &[]));
    }
    for (firewall, commands) in FIREWALLS {
        if run_succeeds(&["systemctl", "is-active", "--quiet", firewall]) {
            let explanation = terminal.t("runs_here_let_kde_connect_through", &[("fw", firewall.into())]);
            println!("  - {explanation}\n      {commands}");
        }
    }
    if let Err(e) = connect::search_for_devices() {
        eprintln!("{e}");
    }
    println!();
    terminal.print_text("looking_for_devices");
    thread::sleep(SECOND * SEARCH_SECONDS);
    let mut nearby_devices: Vec<_> = read_devices(false)
        .ok()?
        .into_iter()
        .filter(|device| device.is_reachable && !device.is_paired)
        .collect();
    if nearby_devices.is_empty() {
        terminal.print_text("none_to_pair_with_open_the");
        return None;
    }
    let labels: Vec<_> = nearby_devices.iter().map(|device| device.label(terminal)).collect();
    let mut device = nearby_devices
        .swap_remove(terminal.ask_choice(&terminal.t("pair_with_which_a_number_enter", &[]), &labels)?);
    if terminal.is_dry_run {
        terminal.print_text("dry_run_no_pairing_asked_for");
        return None;
    }
    if let Err(e) = with_object(&device.id, "", |object| object.call("requestPairing", None)) {
        eprintln!("{e}");
        return None;
    }
    let key = with_object(&device.id, "", |object| object.read_property("verificationKey"))
        .ok()
        .and_then(|key| key.get::<String>());
    match key.filter(|key| !key.is_empty()) {
        Some(key) => println!("{}", terminal.t("accept_it_on_the_phone_it", &[("key", key.into())])),
        None => terminal.print_text("accept_it_on_the_phone_waiting"),
    }
    for _ in 0..ACCEPT_TIME_LIMIT_SECONDS {
        thread::sleep(SECOND);
        if is_property_true(&device.id, "isPaired") {
            terminal.print_text("paired");
            device.is_paired = true;
            return Some(device);
        }
    }
    _ = with_object(&device.id, "", |object| object.call("cancelPairing", None));
    terminal.print_text("not_accepted_in_time_run_this");
    None
}

fn report_missing_plugins(terminal: &Terminal, phone: &Device) {
    let name_value = || [("name", phone.name.as_str().into())];
    println!();
    if !phone.is_reachable {
        println!("{}", terminal.t("isn_t_reachable_now_so_what", &name_value()));
        return;
    }
    let answer = with_object(&phone.id, "", |object| object.call("loadedPlugins", None)).ok();
    let loaded_plugins =
        answer.and_then(|answer| answer.try_child_get::<Vec<String>>(0).ok()?).unwrap_or_default();
    let missing: Vec<_> = PLUGINS
        .iter()
        .filter(|(plugin, _)| !loaded_plugins.iter().any(|loaded_plugin| loaded_plugin == plugin))
        .collect();
    if missing.is_empty() {
        println!("{}", terminal.t("lets_everything_the_pill_uses_through", &name_value()));
        return;
    }
    println!("{}", terminal.t("on_these_are_off_kde_connect", &name_value()));
    missing.iter().for_each(|(_, purpose_key)| println!("  - {}", terminal.t(purpose_key, &[])));
    terminal.print_text("the_rest_of_the_pill_works");
}
