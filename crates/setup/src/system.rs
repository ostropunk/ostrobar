//! What a pill needs of the system, by a script of its own that's run with sudo.

use crate::run::Run;
use ostrobar_core::catalogue::System;

/// No by default: it changes the system's own folders.
pub fn offer(run: &Run, system: &System) {
    if system.makes.exists() {
        println!("\n  ✓ {}", system.there);
        return;
    }
    let script = system.script.display().to_string();
    let remove = format!("sudo sh {script} --remove");
    println!("\n{}: {}", run.bold_text(&system.name), system.about);
    let values = [("sh", script.as_str().into()), ("remove", remove.into())];
    println!("{}", run.t("it_goes_into_the_system_s_2", &values));
    if run.may(&system.ask, false) && run.command(&["sudo", "sh", &script]) {
        println!("  {}", system.done);
    }
}
