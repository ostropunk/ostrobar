//! Asks the user's own providers of data, which are programs: docs/reference/providers.md. A program is run
//! once for each question.

use crate::Bar;
use ostrobar_core::{
    folders::Folders,
    providers::{self, PROVIDER_API_VERSION},
};
use rustix::process::{Pid, Signal, WaitId, WaitIdOptions, kill_process_group, waitid};
use serde_json::{Map, Value as Json};
use std::{
    collections::BTreeMap,
    fmt,
    io::{self, Read, Write},
    os::unix::process::CommandExt,
    process::{Child, Command, Stdio},
    sync::{Mutex, PoisonError, mpsc},
    thread,
    time::{Duration, Instant},
};

/// How long a program may take to answer.
const ANSWER_TIME_LIMIT: Duration = Duration::from_secs(20);
/// The most that is read of an answer, in bytes.
const MAX_ANSWER_BYTES: u64 = 4 * 1024 * 1024;

/// How long what was read about a provider is used before it is read again.
const REREAD_AFTER: Duration = Duration::from_secs(3);

/// One of the user's own providers. A version of it is kept for as long as the pill runs, and there is a new
/// one when the user has changed `Provider.json`.
#[derive(Debug, PartialEq, Eq)]
pub struct Provider {
    pill: String,
    manifest: providers::Provider,
}

/// Why a provider gave no answer.
#[derive(Debug, PartialEq, Eq)]
pub enum ProviderError {
    Failed(String),
    /// The program's own words, and whether the place is outside the area that it covers.
    Refused(String, bool),
}

impl fmt::Display for ProviderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (Self::Failed(why) | Self::Refused(why, _)) = self;
        f.write_str(why)
    }
}

/// The newest version of each provider, and when it was read.
static READ_PROVIDERS: Mutex<BTreeMap<String, (Instant, &'static Provider)>> = Mutex::new(BTreeMap::new());

impl Provider {
    /// Lists the user's providers for this pill.
    pub fn all(pill: &str) -> Vec<&'static Self> {
        let Ok(folders) = Folders::of_this_program() else { return Vec::new() };
        providers::list_providers(&folders, pill).into_iter().map(|one| Self::remember(pill, one)).collect()
    }

    /// Returns the provider that the user has chosen in the config. If it isn't there, the result has no
    /// program and never answers, but it is there as soon as the user has put it in its folder.
    pub fn chosen(pill: &str, id: &str) -> &'static Self {
        let before = READ_PROVIDERS.lock().unwrap_or_else(PoisonError::into_inner).get(id).copied();
        if let Some((_, before)) = before.filter(|(read, _)| read.elapsed() < REREAD_AFTER) {
            return before;
        }
        let found =
            Folders::of_this_program().and_then(|folders| providers::read_provider(&folders, pill, id));
        let there = found.unwrap_or_else(|why| {
            if before.is_none_or(|(_, before)| !before.is_missing()) {
                eprintln!("{why}");
            }
            providers::Provider::missing(id)
        });
        Self::remember(pill, there)
    }

    /// Keeps a provider for as long as the pill runs. A version that is the same as before isn't kept again.
    fn remember(pill: &str, of: providers::Provider) -> &'static Self {
        let mut read = READ_PROVIDERS.lock().unwrap_or_else(PoisonError::into_inner);
        let id = of.id.clone();
        let before = read.get(&id).map(|(_, before)| *before).filter(|before| before.manifest == of);
        let provider =
            before.unwrap_or_else(|| Box::leak(Box::new(Self { pill: pill.into(), manifest: of })));
        read.insert(id, (Instant::now(), provider));
        provider
    }

    /// Whether the user has chosen it although it isn't there, or can't be used.
    pub fn is_missing(&self) -> bool {
        self.manifest.program.is_empty()
    }

    pub fn id(&self) -> &str {
        &self.manifest.id
    }

    pub fn name(&self) -> &str {
        &self.manifest.name
    }

    /// Returns where the data comes from, each with the address of a page or an empty text.
    pub fn credits(&self) -> impl Iterator<Item = (&str, &str)> {
        self.manifest.credits.iter().map(|(said, link)| (said.as_str(), link.as_str()))
    }

    pub fn plans_trips(&self) -> bool {
        self.manifest.plans_trips
    }

    /// Asks a question and waits for the answer, which `read` turns into what the pill uses. `details` has what
    /// the question is about, as an object. The reason for a failure is written to the log. This takes a
    /// while, so don't call it on the pill's main thread.
    pub fn ask<T>(
        &self,
        question: &str,
        details: Json,
        read: impl Fn(&Json) -> Option<T>,
    ) -> Result<T, ProviderError> {
        // The pill may still have an older version.
        let newest = Self::chosen(&self.pill, self.id());
        let given = newest.ask_with_limit(ANSWER_TIME_LIMIT, question, details).and_then(|answer| {
            read(&answer)
                .ok_or_else(|| ProviderError::Failed(format!("the answer to \"{question}\" can't be used")))
        });
        given.inspect_err(|why| eprintln!("{}: {why}", self.id()))
    }

    fn ask_with_limit(
        &self,
        time_limit: Duration,
        question: &str,
        details: Json,
    ) -> Result<Json, ProviderError> {
        let mut message = Map::from_iter([
            ("api".to_owned(), PROVIDER_API_VERSION.into()),
            ("ask".to_owned(), question.into()),
        ]);
        if let Json::Object(details) = details {
            message.extend(details);
        }
        let said = self.run(&Json::Object(message).to_string(), time_limit).map_err(ProviderError::Failed)?;
        let answer: Json = serde_json::from_slice(&said)
            .map_err(|e| ProviderError::Failed(format!("the answer isn't JSON: {e}")))?;
        match answer.get("error") {
            Some(why) => {
                let why = why.as_str().map_or_else(|| why.to_string(), Into::into);
                Err(ProviderError::Refused(why, answer["outside"] == Json::Bool(true)))
            }
            None => Ok(answer),
        }
    }

    fn run(&self, question: &str, time_limit: Duration) -> Result<Vec<u8>, String> {
        let Some((program, args)) = self.manifest.program.split_first() else {
            return Err("there is no such provider".into());
        };
        let mut command = Command::new(program);
        command.args(args).stdin(Stdio::piped()).stdout(Stdio::piped());
        if let Some(folder) =
            self.manifest.program.last().filter(|file| file.is_absolute()).and_then(|file| file.parent())
        {
            command.current_dir(folder);
        }
        // With a group of its own, everything that the program has started can be stopped with it.
        let mut child = command.process_group(0).spawn().map_err(|e| format!("it can't be started: {e}"))?;
        let given = write_and_read(&mut child, question, time_limit);
        // A program that said nothing gets a moment to end by itself, so that its status says why.
        for _ in 0..20 {
            if has_ended(&child) || given.as_ref().map_or(true, |given| !given.is_empty()) {
                break;
            }
            thread::sleep(Duration::from_millis(10));
        }
        kill_group(&child);
        let status = child.wait().map_err(|e| e.to_string())?;
        let given = given?;
        if given.is_empty() && !status.success() {
            return Err(format!("it ended with {status}"));
        }
        Ok(given)
    }
}

/// Shows under ⚠ when the user has chosen a provider that isn't there, such as a misspelled one.
#[derive(Default)]
pub struct MissingProviders(BTreeMap<String, String>);

impl MissingProviders {
    /// Takes the entries that have chosen a provider that isn't there, each with the text to show. This is
    /// called each time something has happened, and tells the bar only what has changed.
    pub fn report(&mut self, bar: &Bar, now: BTreeMap<String, String>) -> io::Result<()> {
        for (entry, text) in now.iter().filter(|(entry, text)| self.0.get(*entry) != Some(*text)) {
            bar.report_problems(entry, vec![text.clone()])?;
        }
        for entry in self.0.keys().filter(|entry| !now.contains_key(*entry)) {
            bar.report_problems(entry, Vec::new())?;
        }
        self.0 = now;
        Ok(())
    }
}

/// Writes the question and reads the answer, until the program has closed its output or the time is up.
fn write_and_read(child: &mut Child, question: &str, patience: Duration) -> Result<Vec<u8>, String> {
    let (Some(mut to), Some(from)) = (child.stdin.take(), child.stdout.take()) else {
        return Err("it has no input or output".into());
    };
    let question = question.to_owned();
    thread::spawn(move || {
        // A program that doesn't need the question may end without reading it.
        if let Err(e) = to.write_all(question.as_bytes())
            && e.kind() != io::ErrorKind::BrokenPipe
        {
            eprintln!("the question couldn't be written: {e}");
        }
    });
    let (tell, told) = mpsc::channel();
    thread::spawn(move || {
        let mut given = Vec::new();
        let read = from.take(MAX_ANSWER_BYTES + 1).read_to_end(&mut given);
        _ = tell.send(read.map(|_| given));
    });
    match told.recv_timeout(patience) {
        Ok(Ok(given)) if given.len() as u64 > MAX_ANSWER_BYTES => Err("the answer is too long".into()),
        Ok(given) => given.map_err(|e| e.to_string()),
        Err(_) => Err(format!("there was no answer in {} seconds", patience.as_secs())),
    }
}

/// Whether the program has ended. It isn't waited for, so that its number can't be given to another program
/// before `kill_group`.
fn has_ended(child: &Child) -> bool {
    let options = WaitIdOptions::EXITED | WaitIdOptions::NOHANG | WaitIdOptions::NOWAIT;
    let pid = i32::try_from(child.id()).ok().and_then(Pid::from_raw);
    pid.is_none_or(|pid| !matches!(waitid(WaitId::Pid(pid), options), Ok(None)))
}

/// Stops the program and everything that it has started, if they are still running.
fn kill_group(child: &Child) {
    let group = i32::try_from(child.id()).ok().and_then(Pid::from_raw);
    if let Some(group) = group {
        // It fails if they have all ended, which is the usual case.
        _ = kill_process_group(group, Signal::KILL);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::{path::PathBuf, time::Instant};

    fn provider(script: &str) -> Provider {
        let program = vec!["sh".into(), "-c".into(), PathBuf::from(script)];
        Provider {
            pill: "test".into(),
            manifest: providers::Provider { program, ..providers::Provider::missing("test") },
        }
    }

    fn ask(script: &str) -> Result<Json, ProviderError> {
        provider(script).ask_with_limit(Duration::from_secs(1), "sky", json!({ "lat": 1.5 }))
    }

    #[test]
    fn a_question_and_its_answer() {
        assert_eq!(ask("cat"), Ok(json!({ "api": 1, "ask": "sky", "lat": 1.5 })));
        assert_eq!(ask("echo '{}'; exit 3"), Ok(json!({})), "what it said counts");
        let refused = ask(r#"echo '{"error": "far away", "outside": true}'"#);
        assert_eq!(refused, Err(ProviderError::Refused("far away".into(), true)));
    }

    #[test]
    fn what_goes_wrong_is_said() {
        let failed = |script: &str, why: &str| {
            let said = ask(script).expect_err(script).to_string();
            assert!(said.contains(why), "{script}: {said}");
        };
        failed("exit 3", "ended with");
        failed("echo hello", "isn't JSON");
        failed("true", "isn't JSON");
        failed("head -c 5000000 /dev/zero", "too long");
        let since = Instant::now();
        // The second one keeps the output open after the program itself has ended.
        failed("sleep 9", "no answer");
        failed("sleep 9 & echo '{}'", "no answer");
        assert!(since.elapsed() < Duration::from_secs(4), "{:?}", since.elapsed());
        let missing = Provider { pill: "test".into(), manifest: providers::Provider::missing("gone") };
        assert!(missing.is_missing() && missing.ask("sky", Json::Null, |_| Some(())).is_err());
    }
}
