//! What a pill needs in the system itself. The pill has a script for it, which is run with sudo.

use crate::run::Run;
use ostrobar_core::catalogue::System;

/// Offers to run the script. The usual answer is "no", because the script changes the system's own folders.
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
