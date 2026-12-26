//! The changes that the set-up makes in the user's files. Each run keeps a list of its changes and a copy of
//! every file as it was before. That way exactly those changes can be undone, whatever else has been written
//! to the files since.

use ostrobar_core::{files, folders, programs::output_of};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    process::Command,
};

const LIST_FILE: &str = "changes.json";
const UNDONE_EXTENSION: &str = "undone";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Change {
    /// What was changed, in the language of that run.
    pub title: String,
    pub file: PathBuf,
    /// The copy of the file from before this run. None if the file didn't exist.
    pub copy: Option<PathBuf>,
    pub how: ChangeKind,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ChangeKind {
    /// The whole file was written, with this text.
    Written(String),
    /// This text was added at the end of the file.
    Added(String),
    /// Lines were replaced. Each pair is a line before and after.
    Lines(Vec<(String, String)>),
    /// One of the desktop's settings was changed, through gsettings. In that case the `file` of the change is
    /// the setting's name.
    Setting { schema: String, key: String, before: String, after: String },
}

/// The result of undoing a change.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UndoResult {
    /// The file was deleted, because the run had made it.
    Removed,
    Restored,
    /// The added text was removed from the file.
    TextRemoved,
    /// The file or the setting no longer exists.
    Missing,
    /// The file or the setting has been changed since, so it was left as it is.
    ChangedSince,
}

pub struct Changes {
    /// The folder that holds a folder for each run.
    runs_folder: PathBuf,
    /// The folder of this run. None until the first change.
    run_folder: Option<PathBuf>,
    changes: Vec<Change>,
}

impl Changes {
    pub fn new(state: &Path) -> Self {
        Self { runs_folder: state.join("setup"), run_folder: None, changes: Vec::new() }
    }

    /// Writes a whole file, and returns the copy of the old one. If the file is a link, as in a dotfiles
    /// folder, the link stays and the file it points to is written.
    pub fn write_file(&mut self, title: &str, file: &Path, text: &str) -> io::Result<Option<PathBuf>> {
        let file = file.canonicalize().unwrap_or_else(|_| file.into());
        let copy = self.copy_before_change(&file)?;
        self.record(Change {
            title: title.into(),
            file: file.clone(),
            copy: copy.clone(),
            how: ChangeKind::Written(text.into()),
        })?;
        files::save(&file, text)?;
        Ok(copy)
    }

    /// Adds text at the end of a file, or makes the file if it doesn't exist.
    pub fn append(&mut self, title: &str, file: &Path, block: &str) -> io::Result<()> {
        let Some(old_text) = folders::read_file(file)? else {
            return self.write_file(title, file, block.trim_start_matches('\n')).map(|_| ());
        };
        let copy = self.copy_before_change(file)?;
        let block =
            if old_text.is_empty() || old_text.ends_with('\n') { block.into() } else { format!("\n{block}") };
        self.record(Change {
            title: title.into(),
            file: file.into(),
            copy,
            how: ChangeKind::Added(block.clone()),
        })?;
        // The text is appended, and the file isn't rewritten, so that a program that watches the file never
        // sees it empty.
        fs::OpenOptions::new().append(true).open(file)?.write_all(block.as_bytes())
    }

    /// Replaces some of the lines in a file.
    pub fn replace_lines(
        &mut self,
        title: &str,
        file: &Path,
        lines: Vec<(String, String)>,
    ) -> io::Result<()> {
        let old_text = folders::read_file(file)?.unwrap_or_default();
        let new_text = replace_lines_in(&old_text, lines.iter().map(|(before, after)| (before, after)));
        let new_text = new_text
            .ok_or_else(|| io::Error::other(format!("{}: it has changed meanwhile", file.display())))?;
        let copy = self.copy_before_change(file)?;
        self.record(Change { title: title.into(), file: file.into(), copy, how: ChangeKind::Lines(lines) })?;
        files::save(&file.canonicalize()?, &new_text)
    }

    /// Changes one of the desktop's settings.
    pub fn set_desktop_setting(
        &mut self,
        title: &str,
        schema: &str,
        key: &str,
        value: &str,
    ) -> io::Result<()> {
        let before = desktop_setting(schema, key).unwrap_or_default();
        let kind =
            ChangeKind::Setting { schema: schema.into(), key: key.into(), before, after: value.into() };
        let setting_name = format!("{schema} {key}").into();
        self.record(Change { title: title.into(), file: setting_name, copy: None, how: kind })?;
        write_desktop_setting(schema, key, value)
    }

    fn copy_before_change(&mut self, file: &Path) -> io::Result<Option<PathBuf>> {
        if let Some(earlier) = self.changes.iter().find(|change| change.file == file) {
            return Ok(earlier.copy.clone());
        }
        if !file.exists() {
            return Ok(None);
        }
        let name = file.file_name().unwrap_or_default().to_string_lossy();
        let copy = self.make_run_folder()?.join(format!("{}-{name}", self.changes.len() + 1));
        fs::copy(file, &copy)?;
        Ok(Some(copy))
    }

    /// Records a change. This happens before the change is made, so that a run that is interrupted can be
    /// undone too.
    fn record(&mut self, change: Change) -> io::Result<()> {
        self.changes.push(change);
        let changes_json = serde_json::to_string_pretty(&self.changes)?;
        files::save(&self.make_run_folder()?.join(LIST_FILE), &changes_json)
    }

    fn make_run_folder(&mut self) -> io::Result<PathBuf> {
        if let Some(run_folder) = &self.run_folder {
            return Ok(run_folder.clone());
        }
        let timestamp = jiff::ZonedDateTime::now().strftime("%Y%m%d-%H%M%S").to_string();
        // Two runs in the same second get a folder each, even if the first of them has already been undone.
        let candidates = (0..).map(|number| {
            self.runs_folder.join(if number == 0 {
                timestamp.clone()
            } else {
                format!("{timestamp}-{number}")
            })
        });
        let new_folder = candidates
            .into_iter()
            .find(|folder| !folder.exists() && !folder.with_extension(UNDONE_EXTENSION).exists())
            .unwrap_or_else(|| self.runs_folder.join(&timestamp));
        fs::create_dir_all(&new_folder)?;
        Ok(self.run_folder.insert(new_folder).clone())
    }

    /// Returns the runs that can be undone, newest first: the folder, the time and the changes of each.
    pub fn runs(&self) -> Vec<(PathBuf, String, Vec<Change>)> {
        let folders =
            fs::read_dir(&self.runs_folder).into_iter().flatten().flatten().map(|entry| entry.path());
        let read_run = |folder: PathBuf| {
            if folder.extension().is_some_and(|extension| extension == UNDONE_EXTENSION) {
                return None;
            }
            let changes = serde_json::from_str(&fs::read_to_string(folder.join(LIST_FILE)).ok()?).ok()?;
            let name = folder.file_name()?.to_str()?;
            let time = jiff::civil::DateTime::strptime("%Y%m%d-%H%M%S", name.get(..15)?).ok()?;
            let time_text = time.strftime("%Y-%m-%d %H:%M").to_string();
            Some((folder, time_text, changes))
        };
        let mut runs: Vec<_> = folders.filter_map(read_run).collect();
        runs.sort_by(|a, b| b.0.cmp(&a.0));
        runs
    }
}

/// Marks a run as undone, so that it isn't offered again. Its copies are kept.
pub fn mark_undone(run_folder: &Path) -> io::Result<PathBuf> {
    let undone_folder = run_folder.with_extension(UNDONE_EXTENSION);
    fs::rename(run_folder, &undone_folder)?;
    Ok(undone_folder)
}

/// Undoes a change, if what it did is still there.
pub fn undo_change(change: &Change) -> io::Result<UndoResult> {
    let Change { file, how: kind, copy, .. } = change;
    if let ChangeKind::Setting { schema, key, before, after } = kind {
        return undo_setting(schema, key, before, after);
    }
    let Some(text) = folders::read_file(file)? else { return Ok(UndoResult::Missing) };
    // Several changes to the same file share the copy from before the run, so undoing the last of them may have undone
    // this one too.
    if copy.as_ref().and_then(|copy| fs::read_to_string(copy).ok()).is_some_and(|old_text| old_text == text) {
        return Ok(UndoResult::Restored);
    }
    let new_text = match kind {
        ChangeKind::Written(written_text) if *written_text != text => return Ok(UndoResult::ChangedSince),
        ChangeKind::Written(_) => match copy {
            None => {
                fs::remove_file(file)?;
                // Its folder is deleted too, in case it was made for the file. A folder that isn't empty
                // stays, because it can't be deleted this way.
                _ = file.parent().map(fs::remove_dir);
                return Ok(UndoResult::Removed);
            }
            Some(copy) => fs::read_to_string(copy)?,
        },
        ChangeKind::Added(block) => match text.rfind(block) {
            Some(index) => {
                let (before, after) = (&text[..index], &text[index + block.len()..]);
                // The file's last line may not have ended with a line break before the text was added.
                // Without one here, what comes after the added text would continue on that line.
                let separator =
                    if before.is_empty() || before.ends_with('\n') || after.is_empty() { "" } else { "\n" };
                format!("{before}{separator}{after}")
            }
            None => return Ok(UndoResult::ChangedSince),
        },
        ChangeKind::Lines(lines) => {
            match replace_lines_in(&text, lines.iter().map(|(before, after)| (after, before))) {
                Some(new_text) => new_text,
                None => return Ok(UndoResult::ChangedSince),
            }
        }
        ChangeKind::Setting { .. } => return Ok(UndoResult::ChangedSince),
    };
    files::save(&file.canonicalize()?, &new_text)?;
    Ok(if matches!(kind, ChangeKind::Added(_)) { UndoResult::TextRemoved } else { UndoResult::Restored })
}

fn undo_setting(schema: &str, key: &str, before: &str, after: &str) -> io::Result<UndoResult> {
    match desktop_setting(schema, key) {
        None => Ok(UndoResult::Missing),
        Some(current) if current != after => Ok(UndoResult::ChangedSince),
        Some(_) => write_desktop_setting(schema, key, before).map(|()| UndoResult::Restored),
    }
}

/// Returns the value of one of the desktop's settings, or None if there is no such setting.
pub fn desktop_setting(schema: &str, key: &str) -> Option<String> {
    output_of(&["gsettings", "get", schema, key])
}

fn write_desktop_setting(schema: &str, key: &str, value: &str) -> io::Result<()> {
    let status = Command::new("gsettings").args(["set", schema, key, value]).status()?;
    if status.success() { Ok(()) } else { Err(io::Error::other(format!("gsettings: {schema} {key}"))) }
}

/// Replaces lines in a text. Each pair replaces the first line that matches exactly. Returns None if one of
/// the lines isn't there.
fn replace_lines_in<'a>(text: &str, lines: impl Iterator<Item = (&'a String, &'a String)>) -> Option<String> {
    let mut all_lines: Vec<&str> = text.split('\n').collect();
    for (old_line, new_line) in lines {
        let index = all_lines.iter().position(|line| line == old_line)?;
        all_lines[index] = new_line;
    }
    Some(all_lines.join("\n"))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    struct TestFolder(PathBuf);
    impl TestFolder {
        fn new(name: &str) -> Self {
            let folder = std::env::temp_dir().join(format!("ostrobar-setup-{name}-{}", std::process::id()));
            _ = fs::remove_dir_all(&folder);
            fs::create_dir_all(&folder).unwrap();
            Self(folder)
        }
        fn read_text(&self, file: &str) -> String {
            fs::read_to_string(self.0.join(file)).unwrap()
        }
    }
    impl Drop for TestFolder {
        fn drop(&mut self) {
            _ = fs::remove_dir_all(&self.0);
        }
    }

    fn undo_last_run(changes: &Changes) -> Vec<UndoResult> {
        let (folder, _, run_changes) = changes.runs().remove(0);
        let results = run_changes.iter().rev().map(|change| undo_change(change).unwrap()).collect();
        mark_undone(&folder).unwrap();
        results
    }

    #[test]
    fn undoing_a_run_keeps_later_text() {
        let home = TestFolder::new("back");
        let (existing_file, new_file) = (home.0.join("hypr.lua"), home.0.join("new/config.json"));
        fs::write(&existing_file, "start(\"waybar\")\nlast").unwrap();
        let mut changes = Changes::new(&home.0.join("state"));
        assert!(changes.runs().is_empty());
        changes.append("the bar", &existing_file, "\n-- the bar\nstart()\n").unwrap();
        changes
            .replace_lines(
                "another",
                &existing_file,
                vec![("start(\"waybar\")".into(), "-- start(\"waybar\")".into())],
            )
            .unwrap();
        changes.write_file("config", &new_file, "{}\n").unwrap();
        assert_eq!(home.read_text("hypr.lua"), "-- start(\"waybar\")\nlast\n\n-- the bar\nstart()\n");
        let run = changes.runs().remove(0);
        assert_eq!(run.2.len(), 3);
        assert_eq!(
            fs::read_to_string(run.2[1].copy.as_ref().unwrap()).unwrap(),
            "start(\"waybar\")\nlast",
            "as before the run"
        );

        fs::write(&existing_file, format!("{}mine()\n", home.read_text("hypr.lua"))).unwrap();
        assert_eq!(
            undo_last_run(&changes),
            [UndoResult::Removed, UndoResult::Restored, UndoResult::TextRemoved]
        );
        assert_eq!(home.read_text("hypr.lua"), "start(\"waybar\")\nlast\nmine()\n");
        assert!(!new_file.parent().unwrap().exists() && changes.runs().is_empty());
    }

    #[test]
    fn later_changes_are_not_undone() {
        let home = TestFolder::new("left");
        let (a, b, c) = (home.0.join("a"), home.0.join("b"), home.0.join("c"));
        for file in [&a, &b, &c] {
            fs::write(file, "one\ntwo\n").unwrap();
        }
        let mut changes = Changes::new(&home.0.join("state"));
        changes.write_file("a", &a, "three\n").unwrap();
        changes.append("b", &b, "more\n").unwrap();
        changes.replace_lines("c", &c, vec![("two".into(), "-- two".into())]).unwrap();
        assert!(changes.replace_lines("c", &c, vec![("two".into(), "x".into())]).is_err());
        fs::write(&a, "four\n").unwrap();
        fs::write(&b, "one\n").unwrap();
        fs::remove_file(&c).unwrap();
        assert_eq!(
            undo_last_run(&changes),
            [UndoResult::Missing, UndoResult::ChangedSince, UndoResult::ChangedSince]
        );
        assert_eq!((home.read_text("a"), home.read_text("b")), ("four\n".into(), "one\n".into()));
    }

    #[test]
    fn a_link_stays_a_link() {
        let home = TestFolder::new("link");
        let (real_file, link) = (home.0.join("dotfiles.json"), home.0.join("config.json"));
        fs::write(&real_file, "old").unwrap();
        std::os::unix::fs::symlink(&real_file, &link).unwrap();
        let mut changes = Changes::new(&home.0.join("state"));
        changes.write_file("config", &link, "new").unwrap();
        assert!(link.is_symlink());
        assert_eq!(home.read_text("dotfiles.json"), "new");
        assert_eq!(undo_last_run(&changes), [UndoResult::Restored]);
        assert!(link.is_symlink() && home.read_text("dotfiles.json") == "old");
    }

    /// Tries every run of up to three changes to the same file.
    #[test]
    fn undoing_a_whole_run_brings_the_file_back_and_says_so() {
        #[derive(Debug, Clone, Copy)]
        enum Event {
            Write(&'static str),
            Append,
            ReplaceLine,
        }
        let events = [Event::Write("three\n"), Event::Write("four\n"), Event::Append, Event::ReplaceLine];
        for old_text in [Some("one\ntwo\n"), None] {
            ostrobar_fuzz::explore(&events, |events| {
                let home = TestFolder::new("whole-run");
                let file = home.0.join("made/config");
                if let Some(old_text) = old_text {
                    fs::create_dir_all(file.parent().unwrap()).unwrap();
                    fs::write(&file, old_text).unwrap();
                }
                let mut changes = Changes::new(&home.0.join("state"));
                for event in events.iter().take(3) {
                    match event {
                        Event::Write(text) => _ = changes.write_file("all", &file, text).unwrap(),
                        Event::Append => changes.append("more", &file, "more\n").unwrap(),
                        Event::ReplaceLine => {
                            // It isn't recorded if the line isn't there.
                            _ = changes.replace_lines("line", &file, vec![("two".into(), "2".into())]);
                        }
                    }
                }
                let new_text = fs::read_to_string(&file).ok();
                let results = if changes.changes.is_empty() { Vec::new() } else { undo_last_run(&changes) };
                assert!(!results.contains(&UndoResult::ChangedSince), "{events:?}: {results:?}");
                assert_eq!(fs::read_to_string(&file).ok().as_deref(), old_text, "{events:?}");
                (
                    new_text,
                    changes.changes.iter().map(|change| format!("{:?}", change.how)).collect::<Vec<_>>(),
                )
            });
        }
    }
}
