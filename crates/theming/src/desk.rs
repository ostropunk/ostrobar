//! Where the apps' files are, and how they're written: only what changes, whole, and never over the user's own.

use crate::order::Order;
use std::{
    env, fs, io,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

/// So long a program has to answer, in seconds.
const PATIENCE: &str = "5";
/// The folder a link has to go to, to be ours: this bar's, or the QML bar's.
const OURS: [&str; 4] =
    ["ostrobar-rs/theme", "ostrobar/theme", "ostrobar-rs/theming/apps", "ostrobar/theming/apps"];

pub type Done = Result<bool, String>;

pub struct Desk {
    pub home: PathBuf,
    /// `~/.config`
    pub config: PathBuf,
    /// `~/.local/share`
    pub data: PathBuf,
    /// `$XDG_RUNTIME_DIR`
    pub runtime: Option<PathBuf>,
    /// What's made from the templates.
    pub out: PathBuf,
    pub templates: PathBuf,
    /// It's the user's own desktop. Elsewhere (a test's folders) the files are written, and the programs that run are
    /// left alone: they'd be the user's.
    pub live: bool,
}

fn wrong(path: &Path) -> impl Fn(io::Error) -> String {
    move |e| format!("{}: {e}", path.display())
}

impl Desk {
    pub fn new(out: PathBuf, templates: PathBuf) -> Option<Self> {
        let absolute = |name: &str| env::var_os(name).map(PathBuf::from).filter(|path| path.is_absolute());
        let home = absolute("HOME")?;
        let config = absolute("XDG_CONFIG_HOME").unwrap_or_else(|| home.join(".config"));
        let live = env::var_os("OSTROBAR_LIVE").is_some() || is_live(&home, &config, account().as_deref());
        let data = absolute("XDG_DATA_HOME");
        let data = data.unwrap_or_else(|| if live { home.join(".local/share") } else { out.join("data") });
        // (a test's folders, and the user's home folder: not there)
        let home = if live { home } else { out.join("home") };
        Some(Self { home, config, data, runtime: absolute("XDG_RUNTIME_DIR"), out, templates, live })
    }

    pub fn fill(&self, template: &str, order: &Order) -> Result<String, String> {
        self.fill_with(template, order, &[])
    }

    pub fn fill_with(&self, template: &str, order: &Order, more: &[(&str, &str)]) -> Result<String, String> {
        let path = self.templates.join(template);
        let text = fs::read_to_string(&path).map_err(wrong(&path))?;
        order.fill_with(&text, more).map_err(|e| format!("{template}: {e}"))
    }

    /// A template into the file of that name. True: it's another than it was.
    pub fn make(&self, name: &str, template: &str, order: &Order) -> Done {
        write(&self.out.join(name), &self.fill(template, order)?)
    }

    /// True if any was there.
    pub fn unmake(&self, names: &[&str]) -> Done {
        names.iter().try_fold(false, |gone, name| Ok(remove(&self.out.join(name))? | gone))
    }

    /// The app finds its file by a link. True: it's new. The user's own file, or link, stays.
    pub fn link(&self, at: &Path, name: &str) -> Done {
        self.link_to(at, &self.out.join(name))
    }

    pub fn link_to(&self, at: &Path, to: &Path) -> Done {
        match fs::read_link(at) {
            Ok(there) if there == to => return Ok(false),
            Ok(there) if !is_ours(&there) => {
                return Err(format!(
                    "{}: your own link, not changed (move it away to let the theme in)",
                    at.display()
                ));
            }
            Err(_) if at.exists() => {
                return Err(format!(
                    "{}: your own file, not changed (move it away to let the theme in)",
                    at.display()
                ));
            }
            _ => {}
        }
        put_link(at, to).map(|()| true)
    }

    /// Put in place of the one that's there, so there's always one.
    pub fn link_anew(&self, at: &Path, name: &str) -> Result<(), String> {
        self.link_anew_to(at, &self.out.join(name))
    }

    pub fn link_anew_to(&self, at: &Path, to: &Path) -> Result<(), String> {
        put_link(at, to)
    }

    pub fn unlink(&self, at: &Path, name: &str) -> Done {
        self.unlink_to(at, &self.out.join(name))
    }

    pub fn unlink_to(&self, at: &Path, to: &Path) -> Done {
        if fs::read_link(at).is_ok_and(|there| there == to) { remove(at) } else { Ok(false) }
    }

    /// A program is told, when it's the user's own desktop. One that isn't there needn't know.
    pub fn run(&self, command: &[&str]) {
        _ = self.ask(command);
    }

    /// What it says; none when it can't or isn't there.
    pub fn ask(&self, command: &[&str]) -> Option<String> {
        if !self.live {
            return None;
        }
        let done = Command::new("timeout").arg(PATIENCE).args(command).stdin(Stdio::null()).output().ok()?;
        done.status.success().then(|| String::from_utf8_lossy(&done.stdout).trim().to_owned())
    }
}

fn put_link(at: &Path, to: &Path) -> Result<(), String> {
    let new = beside(at);
    folder_of(at)?;
    remove(&new)?;
    std::os::unix::fs::symlink(to, &new).map_err(wrong(&new))?;
    fs::rename(&new, at).map_err(wrong(at))
}

fn is_ours(link: &Path) -> bool {
    OURS.iter().any(|ours| link.ancestors().any(|folder| folder.ends_with(ours)))
}

/// Only the user's own home, and the config folder every program there reads: a test's may be in the home folder too.
fn is_live(home: &Path, config: &Path, account: Option<&Path>) -> bool {
    config == home.join(".config") && account.is_none_or(|own| own == home)
}

/// The home folder of who this runs as, by the system's list.
fn account() -> Option<PathBuf> {
    let (all, own) =
        (fs::read_to_string("/etc/passwd").ok()?, rustix::process::getuid().as_raw().to_string());
    all.lines().find_map(|line| {
        let parts: Vec<_> = line.split(':').collect();
        (parts.get(2) == Some(&own.as_str())).then(|| parts.get(5).map(PathBuf::from)).flatten()
    })
}

fn beside(path: &Path) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_owned();
    name.push(".ostrobar-new");
    path.with_file_name(name)
}

fn folder_of(path: &Path) -> Result<(), String> {
    path.parent().map_or(Ok(()), |folder| fs::create_dir_all(folder).map_err(wrong(folder)))
}

/// "" when it isn't there.
pub fn read(path: &Path) -> Result<String, String> {
    match fs::read_to_string(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(String::new()),
        read => read.map_err(wrong(path)),
    }
}

/// Whole or not at all, and only when it's another: true then. Through a link, to the file it goes to.
pub fn write(path: &Path, text: &str) -> Done {
    if fs::read(path).is_ok_and(|there| there == text.as_bytes()) {
        return Ok(false);
    }
    write_anew(path, text).map(|()| true)
}

/// The same, whether it's another or not: whoever watches it sees a change.
pub fn write_anew(path: &Path, text: &str) -> Result<(), String> {
    folder_of(path)?;
    let path = fs::canonicalize(path).unwrap_or_else(|_| path.to_owned());
    let new = beside(&path);
    fs::write(&new, text).map_err(wrong(&new))?;
    // (who may read it stays as it was)
    if let Ok(old) = fs::metadata(&path) {
        fs::set_permissions(&new, old.permissions()).map_err(wrong(&new))?;
    }
    fs::rename(&new, &path).map_err(wrong(&path))
}

/// True if it was there.
pub fn remove(path: &Path) -> Done {
    match fs::remove_file(path) {
        Ok(()) => Ok(true),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(wrong(path)(e)),
    }
}

/// Whether there's a program of that name.
pub fn is_installed(program: &str) -> bool {
    let folders = env::var_os("PATH").unwrap_or_default();
    env::split_paths(&folders).any(|folder| folder.join(program).is_file())
}

/// A TOML or INI file's "[name]" with what's in it, and the file without that.
pub fn table(text: &str, name: &str) -> (String, String) {
    let (mut its, mut rest, mut inside) = (String::new(), String::new(), false);
    for line in text.split_inclusive('\n') {
        if line.starts_with('[') {
            inside = line.trim_end() == format!("[{name}]");
        }
        if inside { &mut its } else { &mut rest }.push_str(line);
    }
    (its, rest)
}

#[cfg(test)]
pub mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    /// In a folder of its own, which goes with it.
    pub struct Home(pub Desk, pub PathBuf);

    impl Home {
        pub fn new(name: &str) -> Self {
            let home = env::temp_dir().join(format!("ostrobar-theming-{name}-{}", std::process::id()));
            _ = fs::remove_dir_all(&home);
            fs::create_dir_all(&home).unwrap();
            let desk = Desk {
                home: home.clone(),
                config: home.join("config"),
                data: home.join("data"),
                runtime: None,
                out: home.join("state/ostrobar-rs/theme"),
                templates: Path::new(env!("CARGO_MANIFEST_DIR")).join("../../theming"),
                live: false,
            };
            Self(desk, home)
        }
    }

    impl Drop for Home {
        fn drop(&mut self) {
            _ = fs::remove_dir_all(&self.1);
        }
    }

    #[test]
    fn a_tests_folders_are_not_the_users_desktop() {
        let (home, other) = (Path::new("/home/me"), Path::new("/tmp/home"));
        let live = |home: &Path, config: &str| is_live(home, Path::new(config), Some(Path::new("/home/me")));
        assert!(live(home, "/home/me/.config"));
        assert!(!live(home, "/home/me/.cache/test/config") && !live(home, "/tmp/config"));
        assert!(!live(other, "/tmp/home/.config"));
    }

    #[test]
    fn links_are_ours_or_left_alone() {
        let home = Home::new("links");
        let (desk, at) = (&home.0, home.1.join("config/app/style.css"));
        assert_eq!(
            (desk.link(&at, "a"), desk.link(&at, "a"), desk.link(&at, "b")),
            (Ok(true), Ok(false), Ok(true))
        );
        assert_eq!((desk.unlink(&at, "a"), desk.unlink(&at, "b")), (Ok(false), Ok(true)));
        let link = |to: &str| {
            _ = fs::remove_file(&at);
            std::os::unix::fs::symlink(to, &at).unwrap();
        };
        link("/home/me/.local/state/ostrobar/theme/a");
        assert_eq!(desk.link(&at, "a"), Ok(true), "the QML bar's is taken over");
        link("/home/me/dotfiles/style.css");
        assert!(desk.link(&at, "a").is_err() && at.is_symlink(), "a link of the user's own");
        fs::remove_file(&at).unwrap();
        fs::write(&at, "mine").unwrap();
        assert!(desk.link(&at, "a").is_err());
        assert_eq!(read(&at), Ok("mine".into()));
    }

    #[test]
    fn written_through_a_link_and_only_when_it_changes() {
        let home = Home::new("write");
        let (real, link) = (home.1.join("dotfiles/conf"), home.1.join("conf"));
        assert_eq!((write(&real, "a"), write(&real, "a")), (Ok(true), Ok(false)));
        std::os::unix::fs::symlink(&real, &link).unwrap();
        assert_eq!(write(&link, "b"), Ok(true));
        assert!(link.is_symlink() && read(&real) == Ok("b".into()));
        assert_eq!((remove(&link), remove(&link), read(&link)), (Ok(true), Ok(false), Ok(String::new())));
    }

    #[test]
    fn a_table_of_a_file() {
        let text = "a = 1\n[flavor]\ndark = \"x\"\n\n[mgr]\nb = 2\n";
        assert_eq!(
            table(text, "flavor"),
            ("[flavor]\ndark = \"x\"\n\n".into(), "a = 1\n[mgr]\nb = 2\n".into())
        );
        assert_eq!(table("a = 1", "flavor"), (String::new(), "a = 1".into()));
    }
}
