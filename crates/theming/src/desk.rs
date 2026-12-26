//! Where the apps' files are, and how they are written. A file is only written when it changes, it is always
//! replaced as a whole, and the user's own files are never overwritten.

use crate::theme_request::ThemeRequest;
use ostrobar_core::{files, programs::output_of};
use std::{
    env, fs, io,
    path::{Path, PathBuf},
};

/// A link belongs to the bar if it goes to one of these folders. They can't change, because links that were
/// made earlier point there.
const OUR_FOLDERS: [&str; 2] = ["ostrobar/theme", "ostrobar/theming/apps"];

pub type ChangeResult = Result<bool, String>;

pub struct Desk {
    pub home: PathBuf,
    /// The config folder, usually `~/.config`.
    pub config: PathBuf,
    /// The data folder, usually `~/.local/share`.
    pub data: PathBuf,
    /// The runtime folder, `$XDG_RUNTIME_DIR`.
    pub runtime: Option<PathBuf>,
    /// The folder for the files that are made from the templates.
    pub output: PathBuf,
    pub templates: PathBuf,
    /// Whether this is the user's real desktop. Otherwise, such as in a test with folders of its own, the
    /// files are written but running programs aren't told, because they would be the user's.
    pub is_live: bool,
    /// The commands that would have been run on a real desktop.
    #[cfg(test)]
    pub commands: std::cell::RefCell<Vec<String>>,
}

fn describe_error(path: &Path) -> impl Fn(io::Error) -> String {
    move |e| format!("{}: {e}", path.display())
}

impl Desk {
    pub fn new(output: PathBuf, templates: PathBuf) -> Option<Self> {
        let absolute_path =
            |name: &str| env::var_os(name).map(PathBuf::from).filter(|path| path.is_absolute());
        let home = absolute_path("HOME")?;
        let config = absolute_path("XDG_CONFIG_HOME").unwrap_or_else(|| home.join(".config"));
        let is_live_desktop =
            env::var_os("OSTROBAR_LIVE").is_some() || is_live(&home, &config, account_home().as_deref());
        let data = absolute_path("XDG_DATA_HOME");
        let data = data
            .unwrap_or_else(|| if is_live_desktop { home.join(".local/share") } else { output.join("data") });
        // For a test, the home folder is replaced too, so that the user's real one isn't used.
        let home = if is_live_desktop { home } else { output.join("home") };
        Some(Self {
            home,
            config,
            data,
            runtime: absolute_path("XDG_RUNTIME_DIR"),
            output,
            templates,
            is_live: is_live_desktop,
            #[cfg(test)]
            commands: std::cell::RefCell::default(),
        })
    }

    pub fn fill_template(&self, template: &str, theme_request: &ThemeRequest) -> Result<String, String> {
        self.fill_template_with(template, theme_request, &[])
    }

    pub fn fill_template_with(
        &self,
        template: &str,
        theme_request: &ThemeRequest,
        extra_values: &[(&str, &str)],
    ) -> Result<String, String> {
        let path = self.templates.join(template);
        let text = fs::read_to_string(&path).map_err(describe_error(&path))?;
        theme_request.fill_template_with(&text, extra_values).map_err(|e| format!("{template}: {e}"))
    }

    /// Makes a file from a template. Returns true if the file changed.
    pub fn make_file(&self, name: &str, template: &str, theme_request: &ThemeRequest) -> ChangeResult {
        write_if_changed(&self.output.join(name), &self.fill_template(template, theme_request)?)
    }

    /// Removes files that were made here. Returns true if any of them existed.
    pub fn remove_files(&self, names: &[&str]) -> ChangeResult {
        names.iter().try_fold(false, |is_any_removed, name| {
            Ok(remove_file(&self.output.join(name))? | is_any_removed)
        })
    }

    /// Makes the link that an app finds its file by. Returns true if the link is new. If the user has a file
    /// or a link of their own there, it is kept and an error is returned.
    pub fn link(&self, link: &Path, file_name: &str) -> ChangeResult {
        self.link_to(link, &self.output.join(file_name))
    }

    pub fn link_to(&self, link: &Path, target: &Path) -> ChangeResult {
        match fs::read_link(link) {
            Ok(current_target) if current_target == target => return Ok(false),
            Ok(current_target) if !is_ours(&current_target) => {
                return Err(format!(
                    "{}: your own link, not changed (move it away to let the theme in)",
                    link.display()
                ));
            }
            Err(_) if link.exists() => {
                return Err(format!(
                    "{}: your own file, not changed (move it away to let the theme in)",
                    link.display()
                ));
            }
            _ => {}
        }
        write_link(link, target).map(|()| true)
    }

    /// Replaces a link. There is always a link in its place, also while it is being replaced.
    pub fn replace_link(&self, link: &Path, file_name: &str) -> Result<(), String> {
        self.replace_link_to(link, &self.output.join(file_name))
    }

    pub fn replace_link_to(&self, link: &Path, target: &Path) -> Result<(), String> {
        write_link(link, target)
    }

    pub fn unlink(&self, link: &Path, file_name: &str) -> ChangeResult {
        self.unlink_to(link, &self.output.join(file_name))
    }

    pub fn unlink_to(&self, link: &Path, target: &Path) -> ChangeResult {
        if fs::read_link(link).is_ok_and(|current_target| current_target == target) {
            remove_file(link)
        } else {
            Ok(false)
        }
    }

    /// Runs a command to tell a program about the change, if this is the user's real desktop. It doesn't
    /// matter if the program doesn't exist.
    pub fn run_command(&self, command: &[&str]) {
        _ = self.command_output(command);
    }

    /// Returns what a command prints, or None if it fails, doesn't exist or this isn't the user's real
    /// desktop.
    pub fn command_output(&self, command: &[&str]) -> Option<String> {
        #[cfg(test)]
        self.commands.borrow_mut().push(command.join(" "));
        if self.is_live { output_of(command) } else { None }
    }
}

fn write_link(link: &Path, target: &Path) -> Result<(), String> {
    let new_link = temporary_path(link);
    make_parent_folder(link)?;
    remove_file(&new_link)?;
    std::os::unix::fs::symlink(target, &new_link).map_err(describe_error(&new_link))?;
    fs::rename(&new_link, link).map_err(describe_error(link))
}

fn is_ours(link: &Path) -> bool {
    OUR_FOLDERS.iter().any(|our_folder| link.ancestors().any(|folder| folder.ends_with(our_folder)))
}

/// Whether this is the user's real desktop. That requires both the user's own home folder and the usual
/// config folder in it, because the folders of a test can be inside the home folder too.
fn is_live(home: &Path, config: &Path, account_home: Option<&Path>) -> bool {
    config == home.join(".config") && account_home.is_none_or(|own_home| own_home == home)
}

/// Returns the home folder of the user that runs this program, from the system's list of users.
fn account_home() -> Option<PathBuf> {
    let (user_list, own_id) =
        (fs::read_to_string("/etc/passwd").ok()?, rustix::process::getuid().as_raw().to_string());
    user_list.lines().find_map(|line| {
        let fields: Vec<_> = line.split(':').collect();
        (fields.get(2) == Some(&own_id.as_str())).then(|| fields.get(5).map(PathBuf::from)).flatten()
    })
}

fn temporary_path(path: &Path) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_owned();
    name.push(".ostrobar-new");
    path.with_file_name(name)
}

fn make_parent_folder(path: &Path) -> Result<(), String> {
    path.parent().map_or(Ok(()), |folder| fs::create_dir_all(folder).map_err(describe_error(folder)))
}

/// Returns the text of a file, or an empty text if the file doesn't exist.
pub fn read_or_empty(path: &Path) -> Result<String, String> {
    match fs::read_to_string(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(String::new()),
        result => result.map_err(describe_error(path)),
    }
}

/// Writes a file if its text has changed, and returns whether it had. The file is replaced as a whole, so it
/// is never half written. If the path is a link, the file that it leads to is written.
pub fn write_if_changed(path: &Path, text: &str) -> ChangeResult {
    if fs::read(path).is_ok_and(|current| current == text.as_bytes()) {
        return Ok(false);
    }
    write_always(path, text).map(|()| true)
}

/// Writes a file like [`write_if_changed`], even if the text is the same. A program that watches the file then sees a
/// change.
pub fn write_always(path: &Path, text: &str) -> Result<(), String> {
    files::save(path, text).map_err(describe_error(path))
}

/// Removes a file, and returns whether it existed.
pub fn remove_file(path: &Path) -> ChangeResult {
    match fs::remove_file(path) {
        Ok(()) => Ok(true),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(describe_error(path)(e)),
    }
}

/// Whether there is a program with this name.
pub fn is_installed(program: &str) -> bool {
    let folders = env::var_os("PATH").unwrap_or_default();
    env::split_paths(&folders).any(|folder| folder.join(program).is_file())
}

/// Splits a TOML or INI file. Returns the section `[name]` with everything in it, and the file without that
/// section.
pub fn split_section(text: &str, name: &str) -> (String, String) {
    let (mut section, mut rest, mut is_inside) = (String::new(), String::new(), false);
    for line in text.split_inclusive('\n') {
        if line.starts_with('[') {
            is_inside = line.trim_end() == format!("[{name}]");
        }
        if is_inside { &mut section } else { &mut rest }.push_str(line);
    }
    (section, rest)
}

#[cfg(test)]
pub mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    /// A desktop in a temporary folder, which is removed when this is dropped.
    pub struct TestHome {
        pub desk: Desk,
        pub folder: PathBuf,
    }

    impl TestHome {
        pub fn new(name: &str) -> Self {
            let folder = env::temp_dir().join(format!("ostrobar-theming-{name}-{}", std::process::id()));
            _ = fs::remove_dir_all(&folder);
            fs::create_dir_all(&folder).unwrap();
            let desk = Desk {
                home: folder.clone(),
                config: folder.join("config"),
                data: folder.join("data"),
                runtime: None,
                output: folder.join("state/ostrobar/theme"),
                templates: Path::new(env!("CARGO_MANIFEST_DIR")).join("../../theming"),
                is_live: false,
                commands: std::cell::RefCell::default(),
            };
            Self { desk, folder }
        }
    }

    impl Drop for TestHome {
        fn drop(&mut self) {
            _ = fs::remove_dir_all(&self.folder);
        }
    }

    #[test]
    fn test_folders_are_not_the_users_desktop() {
        let (home, other_home) = (Path::new("/home/me"), Path::new("/tmp/home"));
        let is_live_with =
            |home: &Path, config: &str| is_live(home, Path::new(config), Some(Path::new("/home/me")));
        assert!(is_live_with(home, "/home/me/.config"));
        assert!(!is_live_with(home, "/home/me/.cache/test/config") && !is_live_with(home, "/tmp/config"));
        assert!(!is_live_with(other_home, "/tmp/home/.config"));
    }

    #[test]
    fn only_our_links_are_replaced() {
        let home = TestHome::new("links");
        let (desk, link_path) = (&home.desk, home.folder.join("config/app/style.css"));
        assert_eq!(
            (desk.link(&link_path, "a"), desk.link(&link_path, "a"), desk.link(&link_path, "b")),
            (Ok(true), Ok(false), Ok(true))
        );
        assert_eq!((desk.unlink(&link_path, "a"), desk.unlink(&link_path, "b")), (Ok(false), Ok(true)));
        let make_link = |target: &str| {
            _ = fs::remove_file(&link_path);
            std::os::unix::fs::symlink(target, &link_path).unwrap();
        };
        make_link("/home/me/.local/state/ostrobar/theme/a");
        assert_eq!(desk.link(&link_path, "a"), Ok(true), "the bar's own, made before");
        make_link("/home/me/dotfiles/style.css");
        assert!(desk.link(&link_path, "a").is_err() && link_path.is_symlink(), "a link of the user's own");
        fs::remove_file(&link_path).unwrap();
        fs::write(&link_path, "mine").unwrap();
        assert!(desk.link(&link_path, "a").is_err());
        assert_eq!(read_or_empty(&link_path), Ok("mine".into()));
    }

    #[test]
    fn files_are_written_through_links_and_only_when_changed() {
        let home = TestHome::new("write");
        let (real_file, link) = (home.folder.join("dotfiles/conf"), home.folder.join("conf"));
        assert_eq!(
            (write_if_changed(&real_file, "a"), write_if_changed(&real_file, "a")),
            (Ok(true), Ok(false))
        );
        std::os::unix::fs::symlink(&real_file, &link).unwrap();
        assert_eq!(write_if_changed(&link, "b"), Ok(true));
        assert!(link.is_symlink() && read_or_empty(&real_file) == Ok("b".into()));
        assert_eq!(
            (remove_file(&link), remove_file(&link), read_or_empty(&link)),
            (Ok(true), Ok(false), Ok(String::new()))
        );
    }

    #[test]
    fn a_section_is_split_from_its_file() {
        let text = "a = 1\n[flavor]\ndark = \"x\"\n\n[mgr]\nb = 2\n";
        assert_eq!(
            split_section(text, "flavor"),
            ("[flavor]\ndark = \"x\"\n\n".into(), "a = 1\n[mgr]\nb = 2\n".into())
        );
        assert_eq!(split_section("a = 1", "flavor"), (String::new(), "a = 1".into()));
    }
}
