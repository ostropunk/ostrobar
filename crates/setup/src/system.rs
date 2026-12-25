//! What a pill needs in the system itself. The pill has a script for it, which is run with sudo.

use crate::run::Run;
use ostrobar_core::catalogue::SystemScript;

/// Offers to run the script. The usual answer is "no", because the script changes the system's own folders.
pub fn offer_system_change(run: &Run, system: &SystemScript) {
    if system.created_file.exists() {
        println!("\n  ✓ {}", system.already_done_text);
        return;
    }
    let script = system.path.display().to_string();
    let undo_command = format!("sudo sh {script} --remove");
    println!("\n{}: {}", run.bold_text(&system.name), system.description);
    let values = [("sh", script.as_str().into()), ("remove", undo_command.into())];
    println!("{}", run.t("script_changes_system_files", &values));
    if run.confirm_change(&system.question, false) && run.run_command(&["sudo", "sh", &script]) {
        println!("  {}", system.success_text);
    }
}
