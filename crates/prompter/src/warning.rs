//! The warning that a projector or another screen with the same picture shows the text too. It is there until the user has
//! started or paused a text while it was shown.

use crate::privacy::Audience;
use ostrobar_core::files;
use std::{cell::RefCell, io, path::PathBuf};

pub struct MirrorWarning {
    /// The file that is made when the user has seen the warning. None if it is there already.
    missing_file: RefCell<Option<PathBuf>>,
}

impl MirrorWarning {
    pub fn new(file: PathBuf) -> Self {
        Self { missing_file: RefCell::new(Some(file).filter(|file| !file.exists())) }
    }

    /// Whether the warning is shown together with what the check found. If others see the text anyway, the box says that
    /// instead, and the warning would repeat it or say something else.
    pub fn is_shown(&self, audience: Option<Audience>) -> bool {
        self.missing_file.borrow().is_some() && audience.is_some_and(|audience| !audience.may_see_text())
    }

    /// Never shows the warning again, if it is shown now.
    pub fn remember(&self, audience: Option<Audience>) -> io::Result<()> {
        if !self.is_shown(audience) {
            return Ok(());
        }
        self.missing_file.take().map_or(Ok(()), |file| files::save(&file, ""))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{env, fs, process};

    #[test]
    fn only_a_warning_that_was_shown_is_remembered() {
        let folder = env::temp_dir().join(format!("ostrobar-prompter-warning-{}", process::id()));
        let file = folder.join("seen");
        let warning = MirrorWarning::new(file.clone());
        let others =
            [Audience::RunningRecording, Audience::OtherScreen, Audience::Everybody, Audience::Unknown];
        for audience in others.map(Some).into_iter().chain([None]) {
            warning.remember(audience).unwrap();
            assert!(!file.exists() && !warning.is_shown(audience), "{audience:?}");
        }
        assert!(
            [Audience::Nobody, Audience::NobodyButBlackBox]
                .map(Some)
                .into_iter()
                .all(|audience| warning.is_shown(audience))
        );
        warning.remember(Some(Audience::Nobody)).unwrap();
        assert!(file.exists() && !warning.is_shown(Some(Audience::Nobody)));
        assert!(!MirrorWarning::new(file).is_shown(Some(Audience::Nobody)), "nor the next time");
        fs::remove_dir_all(folder).unwrap();
    }
}
