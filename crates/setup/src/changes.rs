//! What the set-up changes in the user's files. Each run keeps a list of it, with a copy of every file as it was, so that just
//! those changes can be taken back, whatever else has been written there since.

use ostrobar_core::folders;
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

const LIST: &str = "changes.json";
const UNDONE: &str = "undone";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Change {
    /// What it is, in the language of then.
    pub what: String,
    pub file: PathBuf,
    /// The file before this run; none: there was none.
    pub copy: Option<PathBuf>,
    pub how: How,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum How {
    /// All of it is this.
    Written(String),
    /// This was put at its end.
    Added(String),
    /// Lines before and after.
    Lines(Vec<(String, String)>),
    /// One of the desktop's settings (gsettings); `file` is its name then.
    Setting { schema: String, key: String, before: String, after: String },
}

/// What became of one that was to be taken back.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Taken {
    /// The file's gone again.
    Removed,
    Back,
    /// What was added is out of it.
    Out,
    /// There's no such file any more.
    Gone,
    /// It's been changed since: left as it is.
    Changed,
}

pub struct Changes {
    /// Every run's folder is in here.
    all: PathBuf,
    /// This run's, from its first change on.
    own: Option<PathBuf>,
    list: Vec<Change>,
}

impl Changes {
    pub fn new(state: &Path) -> Self {
        Self { all: state.join("setup"), own: None, list: Vec::new() }
    }

    /// The whole file. Through a link, as a dotfiles folder has them: the link stays.
    pub fn write(&mut self, what: &str, file: &Path, text: &str) -> io::Result<Option<PathBuf>> {
        let file = file.canonicalize().unwrap_or_else(|_| file.into());
        let copy = self.copy_of(&file)?;
        self.keep(Change {
            what: what.into(),
            file: file.clone(),
            copy: copy.clone(),
            how: How::Written(text.into()),
        })?;
        put(&file, text)?;
        Ok(copy)
    }

    /// At the end of the file, which is made if it isn't there.
    pub fn add(&mut self, what: &str, file: &Path, block: &str) -> io::Result<()> {
        let Some(old) = folders::read(file)? else {
            return self.write(what, file, block.trim_start_matches('\n')).map(|_| ());
        };
        let copy = self.copy_of(file)?;
        let block = if old.is_empty() || old.ends_with('\n') { block.into() } else { format!("\n{block}") };
        self.keep(Change { what: what.into(), file: file.into(), copy, how: How::Added(block.clone()) })?;
        // (added, not written anew: who follows the file never sees it empty)
        fs::OpenOptions::new().append(true).open(file)?.write_all(block.as_bytes())
    }

    /// Some of its lines as others.
    pub fn replace(&mut self, what: &str, file: &Path, lines: Vec<(String, String)>) -> io::Result<()> {
        let old = folders::read(file)?.unwrap_or_default();
        let new = with_lines(&old, lines.iter().map(|(before, after)| (before, after)));
        let new =
            new.ok_or_else(|| io::Error::other(format!("{}: it has changed meanwhile", file.display())))?;
        let copy = self.copy_of(file)?;
        self.keep(Change { what: what.into(), file: file.into(), copy, how: How::Lines(lines) })?;
        put(&file.canonicalize()?, &new)
    }

    /// One of the desktop's settings.
    pub fn set(&mut self, what: &str, schema: &str, key: &str, value: &str) -> io::Result<()> {
        let before = setting(schema, key).unwrap_or_default();
        let how = How::Setting { schema: schema.into(), key: key.into(), before, after: value.into() };
        let file = format!("{schema} {key}").into();
        self.keep(Change { what: what.into(), file, copy: None, how })?;
        put_setting(schema, key, value)
    }

    fn copy_of(&mut self, file: &Path) -> io::Result<Option<PathBuf>> {
        if let Some(earlier) = self.list.iter().find(|change| change.file == file) {
            return Ok(earlier.copy.clone());
        }
        if !file.exists() {
            return Ok(None);
        }
        let name = file.file_name().unwrap_or_default().to_string_lossy();
        let copy = self.folder()?.join(format!("{}-{name}", self.list.len() + 1));
        fs::copy(file, &copy)?;
        Ok(Some(copy))
    }

    /// Written down before it's done: a run that's stopped half-way can be taken back too.
    fn keep(&mut self, change: Change) -> io::Result<()> {
        self.list.push(change);
        let list = serde_json::to_string_pretty(&self.list)?;
        put(&self.folder()?.join(LIST), &list)
    }

    fn folder(&mut self) -> io::Result<PathBuf> {
        if let Some(own) = &self.own {
            return Ok(own.clone());
        }
        let now = jiff::ZonedDateTime::now().strftime("%Y%m%d-%H%M%S").to_string();
        // (two in a second: each its own, also when the first has been taken back)
        let own = (0..).map(|n| self.all.join(if n == 0 { now.clone() } else { format!("{now}-{n}") }));
        let own = own
            .into_iter()
            .find(|folder| !folder.exists() && !folder.with_extension(UNDONE).exists())
            .unwrap_or_else(|| self.all.join(&now));
        fs::create_dir_all(&own)?;
        Ok(self.own.insert(own).clone())
    }

    /// The runs that can be taken back, the newest first, with when they were.
    pub fn runs(&self) -> Vec<(PathBuf, String, Vec<Change>)> {
        let folders = fs::read_dir(&self.all).into_iter().flatten().flatten().map(|f| f.path());
        let one = |folder: PathBuf| {
            if folder.extension().is_some_and(|e| e == UNDONE) {
                return None;
            }
            let list = serde_json::from_str(&fs::read_to_string(folder.join(LIST)).ok()?).ok()?;
            let name = folder.file_name()?.to_str()?;
            let when = jiff::civil::DateTime::strptime("%Y%m%d-%H%M%S", name.get(..15)?).ok()?;
            let when = when.strftime("%Y-%m-%d %H:%M").to_string();
            Some((folder, when, list))
        };
        let mut all: Vec<_> = folders.filter_map(one).collect();
        all.sort_by(|a, b| b.0.cmp(&a.0));
        all
    }
}

/// A run that's been taken back isn't offered again; its copies stay.
pub fn close(run: &Path) -> io::Result<PathBuf> {
    let closed = run.with_extension(UNDONE);
    fs::rename(run, &closed)?;
    Ok(closed)
}

/// Takes one back, if what it did is still there.
pub fn take_back(change: &Change) -> io::Result<Taken> {
    let Change { file, how, copy, .. } = change;
    if let How::Setting { schema, key, before, after } = how {
        return take_back_setting(schema, key, before, after);
    }
    let Some(text) = folders::read(file)? else { return Ok(Taken::Gone) };
    let new = match how {
        How::Written(written) if *written != text => return Ok(Taken::Changed),
        How::Written(_) => match copy {
            None => {
                fs::remove_file(file)?;
                // (its folder too, if it was made for it: one with something in it stays)
                _ = file.parent().map(fs::remove_dir);
                return Ok(Taken::Removed);
            }
            Some(copy) => fs::read_to_string(copy)?,
        },
        How::Added(block) => match text.rfind(block) {
            Some(at) => {
                let (before, after) = (&text[..at], &text[at + block.len()..]);
                // (the file's last line had no end: what's come after the block isn't to go on from it)
                let end =
                    if before.is_empty() || before.ends_with('\n') || after.is_empty() { "" } else { "\n" };
                format!("{before}{end}{after}")
            }
            None => return Ok(Taken::Changed),
        },
        How::Lines(lines) => match with_lines(&text, lines.iter().map(|(before, after)| (after, before))) {
            Some(new) => new,
            None => return Ok(Taken::Changed),
        },
        How::Setting { .. } => return Ok(Taken::Changed),
    };
    put(&file.canonicalize()?, &new)?;
    Ok(if matches!(how, How::Added(_)) { Taken::Out } else { Taken::Back })
}

fn take_back_setting(schema: &str, key: &str, before: &str, after: &str) -> io::Result<Taken> {
    match setting(schema, key) {
        None => Ok(Taken::Gone),
        Some(now) if now != after => Ok(Taken::Changed),
        Some(_) => put_setting(schema, key, before).map(|()| Taken::Back),
    }
}

/// One of the desktop's settings as it is; none where there's no such setting.
pub fn setting(schema: &str, key: &str) -> Option<String> {
    let said = Command::new("gsettings").args(["get", schema, key]).stderr(Stdio::null()).output().ok()?;
    said.status.success().then(|| String::from_utf8_lossy(&said.stdout).trim().into())
}

fn put_setting(schema: &str, key: &str, value: &str) -> io::Result<()> {
    let done = Command::new("gsettings").args(["set", schema, key, value]).status()?;
    if done.success() { Ok(()) } else { Err(io::Error::other(format!("gsettings: {schema} {key}"))) }
}

/// Each line once, the first that's just so; none when one isn't there.
fn with_lines<'a>(text: &str, lines: impl Iterator<Item = (&'a String, &'a String)>) -> Option<String> {
    let mut all: Vec<&str> = text.split('\n').collect();
    for (from, to) in lines {
        let at = all.iter().position(|line| line == from)?;
        all[at] = to;
    }
    Some(all.join("\n"))
}

/// Whole or not at all; who may read it stays as it was.
fn put(file: &Path, text: &str) -> io::Result<()> {
    if let Some(folder) = file.parent() {
        fs::create_dir_all(folder)?;
    }
    let mut new = file.as_os_str().to_owned();
    new.push(".ostrobar-new");
    fs::write(&new, text)?;
    if let Ok(old) = fs::metadata(file) {
        fs::set_permissions(&new, old.permissions())?;
    }
    fs::rename(new, file)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    struct Folder(PathBuf);
    impl Folder {
        fn new(name: &str) -> Self {
            let folder = std::env::temp_dir().join(format!("ostrobar-setup-{name}-{}", std::process::id()));
            _ = fs::remove_dir_all(&folder);
            fs::create_dir_all(&folder).unwrap();
            Self(folder)
        }
        fn text(&self, file: &str) -> String {
            fs::read_to_string(self.0.join(file)).unwrap()
        }
    }
    impl Drop for Folder {
        fn drop(&mut self) {
            _ = fs::remove_dir_all(&self.0);
        }
    }

    fn undo(changes: &Changes) -> Vec<Taken> {
        let (folder, _, list) = changes.runs().remove(0);
        let taken = list.iter().rev().map(|change| take_back(change).unwrap()).collect();
        close(&folder).unwrap();
        taken
    }

    #[test]
    fn a_run_is_taken_back_and_what_came_after_it_stays() {
        let home = Folder::new("back");
        let (conf, new) = (home.0.join("hypr.lua"), home.0.join("new/config.json"));
        fs::write(&conf, "start(\"waybar\")\nlast").unwrap();
        let mut changes = Changes::new(&home.0.join("state"));
        assert!(changes.runs().is_empty());
        changes.add("the bar", &conf, "\n-- the bar\nstart()\n").unwrap();
        changes
            .replace("another", &conf, vec![("start(\"waybar\")".into(), "-- start(\"waybar\")".into())])
            .unwrap();
        changes.write("config", &new, "{}\n").unwrap();
        assert_eq!(home.text("hypr.lua"), "-- start(\"waybar\")\nlast\n\n-- the bar\nstart()\n");
        let run = changes.runs().remove(0);
        assert_eq!(run.2.len(), 3);
        assert_eq!(
            fs::read_to_string(run.2[1].copy.as_ref().unwrap()).unwrap(),
            "start(\"waybar\")\nlast",
            "as before the run"
        );

        fs::write(&conf, format!("{}mine()\n", home.text("hypr.lua"))).unwrap();
        assert_eq!(undo(&changes), [Taken::Removed, Taken::Back, Taken::Out]);
        assert_eq!(home.text("hypr.lua"), "start(\"waybar\")\nlast\nmine()\n");
        assert!(!new.parent().unwrap().exists() && changes.runs().is_empty());
    }

    #[test]
    fn whats_been_changed_since_is_left() {
        let home = Folder::new("left");
        let (a, b, c) = (home.0.join("a"), home.0.join("b"), home.0.join("c"));
        for file in [&a, &b, &c] {
            fs::write(file, "one\ntwo\n").unwrap();
        }
        let mut changes = Changes::new(&home.0.join("state"));
        changes.write("a", &a, "three\n").unwrap();
        changes.add("b", &b, "more\n").unwrap();
        changes.replace("c", &c, vec![("two".into(), "-- two".into())]).unwrap();
        assert!(changes.replace("c", &c, vec![("two".into(), "x".into())]).is_err());
        fs::write(&a, "four\n").unwrap();
        fs::write(&b, "one\n").unwrap();
        fs::remove_file(&c).unwrap();
        assert_eq!(undo(&changes), [Taken::Gone, Taken::Changed, Taken::Changed]);
        assert_eq!((home.text("a"), home.text("b")), ("four\n".into(), "one\n".into()));
    }

    #[test]
    fn a_link_stays_one() {
        let home = Folder::new("link");
        let (real, link) = (home.0.join("dotfiles.json"), home.0.join("config.json"));
        fs::write(&real, "old").unwrap();
        std::os::unix::fs::symlink(&real, &link).unwrap();
        let mut changes = Changes::new(&home.0.join("state"));
        changes.write("config", &link, "new").unwrap();
        assert!(link.is_symlink());
        assert_eq!(home.text("dotfiles.json"), "new");
        assert_eq!(undo(&changes), [Taken::Back]);
        assert!(link.is_symlink() && home.text("dotfiles.json") == "old");
    }
}
