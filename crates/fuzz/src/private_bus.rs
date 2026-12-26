//! A D-Bus of a test's own, so that nothing it does is seen by the programs on the desktop.

use std::{
    env, fs,
    io::{BufRead, BufReader},
    path::PathBuf,
    process::{self, Child, Command, Stdio},
    sync::atomic::{AtomicU32, Ordering},
};

/// No folder with services is named, so the bus never starts a program by itself.
const CONFIG: &str = r#"<busconfig>
    <type>session</type>
    <listen>unix:tmpdir=FOLDER</listen>
    <policy context="default">
        <allow send_destination="*" eavesdrop="true"/>
        <allow eavesdrop="true"/>
        <allow own="*"/>
    </policy>
</busconfig>"#;

/// It is closed when this is dropped, and everyone on it then loses their connection.
#[derive(Debug)]
pub struct PrivateBus {
    daemon: Child,
    pub address: String,
}

impl PrivateBus {
    /// # Panics
    ///
    /// If `dbus-daemon` isn't installed, because the test can't do without it.
    pub fn start() -> Self {
        static BUS_COUNT: AtomicU32 = AtomicU32::new(0);
        let number = BUS_COUNT.fetch_add(1, Ordering::Relaxed);
        let folder = env::temp_dir();
        let config_file = folder.join(format!("ostrobar-bus-{}-{number}.conf", process::id()));
        fs::write(&config_file, CONFIG.replace("FOLDER", &folder.to_string_lossy()))
            .expect("the config is saved");
        let mut command = Command::new("dbus-daemon");
        command.arg("--config-file").arg(&config_file).args(["--nofork", "--print-address"]);
        let mut daemon = command.stdout(Stdio::piped()).spawn().expect("dbus-daemon is installed");
        let mut address = String::new();
        if let Some(output) = daemon.stdout.take() {
            let _ = BufReader::new(output).read_line(&mut address);
        }
        // It has read its config by the time it says its address.
        let _ = fs::remove_file(config_file);
        let address = address.trim().to_owned();
        assert!(!address.is_empty(), "dbus-daemon didn't say its address");
        Self { daemon, address }
    }

    fn socket(&self) -> Option<PathBuf> {
        Some(self.address.strip_prefix("unix:path=")?.split(',').next()?.into())
    }
}

impl Drop for PrivateBus {
    fn drop(&mut self) {
        let _ = self.daemon.kill();
        let _ = self.daemon.wait();
        if let Some(socket) = self.socket() {
            let _ = fs::remove_file(socket);
        }
    }
}
