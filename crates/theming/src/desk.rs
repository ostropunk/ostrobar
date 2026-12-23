//! Where the apps' files are, and how they are written. A file is only written when it changes, it is always
//! replaced as a whole, and the user's own files are never overwritten.

use crate::order::Order;
use ostrobar_core::programs::asked;
use std::{
    env, fs, io,
    path::{Path, PathBuf},
};

/// A link belongs to the bar if it goes to one of these folders. They can't change, because links that were
/// made earlier point there.
const OURS: [&str; 2] = ["ostrobar/theme", "ostrobar/theming/apps"];

pub type Done = Result<bool, String>;

pub struct Desk {
    pub home: PathBuf,
    /// The config folder, usually `~/.config`.
    pub config: PathBuf,
    /// The data folder, usually `~/.local/share`.
    pub data: PathBuf,
    /// The runtime folder, `$XDG_RUNTIME_DIR`.
    pub runtime: Option<PathBuf>,
    /// The folder for the files that are made from the templates.
    pub out: PathBuf,
    pub templates: PathBuf,
    /// Whether this is the user's real desktop. Otherwise, such as in a test with folders of its own, the
    /// files are written but running programs aren't told, because they would be the user's.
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
        // For a test, the home folder is replaced too, so that the user's real one isn't used.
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

    /// Makes a file from a template. Returns true if the file changed.
    pub fn make(&self, name: &str, template: &str, order: &Order) -> Done {
        write(&self.out.join(name), &self.fill(template, order)?)
    }

    /// Removes files that were made here. Returns true if any of them existed.
    pub fn unmake(&self, names: &[&str]) -> Done {
        names.iter().try_fold(false, |gone, name| Ok(remove(&self.out.join(name))? | gone))
    }

    /// Makes the link that an app finds its file by. Returns true if the link is new. If the user has a file
    /// or a link of their own there, it is kept and an error is returned.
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

    /// Replaces a link. There is always a link in its place, also while it is being replaced.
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

    /// Runs a command to tell a program about the change, if this is the user's real desktop. It doesn't
    /// matter if the program doesn't exist.
    pub fn run(&self, command: &[&str]) {
        _ = self.ask(command);
    }

    /// Returns what a command prints, or None if it fails, doesn't exist or this isn't the user's real
    /// desktop.
    pub fn ask(&self, command: &[&str]) -> Option<String> {
        if self.live { asked(command) } else { None }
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

/// Whether this is the user's real desktop. That requires both the user's own home folder and the usual
/// config folder in it, because the folders of a test can be inside the home folder too.
fn is_live(home: &Path, config: &Path, account: Option<&Path>) -> bool {
    config == home.join(".config") && account.is_none_or(|own| own == home)
}

/// Returns the home folder of the user that runs this program, from the system's list of users.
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

/// Returns the text of a file, or an empty text if the file doesn't exist.
pub fn read(path: &Path) -> Result<String, String> {
    match fs::read_to_string(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(String::new()),
        read => read.map_err(wrong(path)),
    }
}

/// Writes a file if its text has changed, and returns whether it had. The file is replaced as a whole, so it
/// is never half written. If the path is a link, the file that it leads to is written.
pub fn write(path: &Path, text: &str) -> Done {
    if fs::read(path).is_ok_and(|there| there == text.as_bytes()) {
        return Ok(false);
    }
    write_anew(path, text).map(|()| true)
}

/// Writes a file like [`write()`], even if the text is the same. A program that watches the file then sees a
/// change.
pub fn write_anew(path: &Path, text: &str) -> Result<(), String> {
    folder_of(path)?;
    let path = fs::canonicalize(path).unwrap_or_else(|_| path.to_owned());
    let new = beside(&path);
    fs::write(&new, text).map_err(wrong(&new))?;
    // The file keeps its permissions.
    if let Ok(old) = fs::metadata(&path) {
        fs::set_permissions(&new, old.permissions()).map_err(wrong(&new))?;
    }
    fs::rename(&new, &path).map_err(wrong(&path))
}

/// Removes a file, and returns whether it existed.
pub fn remove(path: &Path) -> Done {
    match fs::remove_file(path) {
        Ok(()) => Ok(true),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(wrong(path)(e)),
    }
}

/// Whether there is a program with this name.
pub fn is_installed(program: &str) -> bool {
    let folders = env::var_os("PATH").unwrap_or_default();
    env::split_paths(&folders).any(|folder| folder.join(program).is_file())
}

/// Splits a TOML or INI file. Returns the section "[name]" with everything in it, and the file without that
/// section.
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

    /// A desktop in a temporary folder, which is removed when this is dropped.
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
                out: home.join("state/ostrobar/theme"),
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
        assert_eq!(desk.link(&at, "a"), Ok(true), "the bar's own, made before");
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
