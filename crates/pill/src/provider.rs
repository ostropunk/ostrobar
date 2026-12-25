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
    /// The reason is in the program's own words. `is_outside_area` means that it doesn't cover the place.
    Refused {
        reason: String,
        is_outside_area: bool,
    },
}

impl fmt::Display for ProviderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (Self::Failed(reason) | Self::Refused { reason, .. }) = self;
        f.write_str(reason)
    }
}

/// The newest version of each provider, and when it was read.
static PROVIDER_CACHE: Mutex<BTreeMap<String, (Instant, &'static Provider)>> = Mutex::new(BTreeMap::new());

impl Provider {
    /// Lists the user's providers for this pill.
    pub fn list_for_pill(pill: &str) -> Vec<&'static Self> {
        let Ok(folders) = Folders::of_this_program() else { return Vec::new() };
        providers::list_providers(&folders, pill)
            .into_iter()
            .map(|manifest| Self::cache_provider(pill, manifest))
            .collect()
    }

    /// Returns the provider that the user has chosen in the config. If it isn't there, the result has no
    /// program and never answers, but it is there as soon as the user has put it in its folder.
    pub fn with_id(pill: &str, id: &str) -> &'static Self {
        let cached = PROVIDER_CACHE.lock().unwrap_or_else(PoisonError::into_inner).get(id).copied();
        if let Some((_, provider)) = cached.filter(|(read_at, _)| read_at.elapsed() < REREAD_AFTER) {
            return provider;
        }
        let read_manifest =
            Folders::of_this_program().and_then(|folders| providers::read_provider(&folders, pill, id));
        let manifest = read_manifest.unwrap_or_else(|reason| {
            if cached.is_none_or(|(_, provider)| !provider.is_missing()) {
                eprintln!("{reason}");
            }
            providers::Provider::missing(id)
        });
        Self::cache_provider(pill, manifest)
    }

    /// Keeps a provider for as long as the pill runs. A version that is the same as before isn't kept again.
    fn cache_provider(pill: &str, manifest: providers::Provider) -> &'static Self {
        let mut cached_providers = PROVIDER_CACHE.lock().unwrap_or_else(PoisonError::into_inner);
        let id = manifest.id.clone();
        let unchanged_provider = cached_providers
            .get(&id)
            .map(|(_, provider)| *provider)
            .filter(|provider| provider.manifest == manifest);
        let provider =
            unchanged_provider.unwrap_or_else(|| Box::leak(Box::new(Self { pill: pill.into(), manifest })));
        cached_providers.insert(id, (Instant::now(), provider));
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
        self.manifest.credits.iter().map(|(text, link)| (text.as_str(), link.as_str()))
    }

    pub fn can_plan_trips(&self) -> bool {
        self.manifest.plans_trips
    }

    /// Asks a question and waits for the answer, which `read_answer` turns into what the pill uses. `details` has what
    /// the question is about, as an object. The reason for a failure is written to the log. This takes a
    /// while, so don't call it on the pill's main thread.
    pub fn ask<T>(
        &self,
        question: &str,
        details: Json,
        read_answer: impl Fn(&Json) -> Option<T>,
    ) -> Result<T, ProviderError> {
        // The pill may still have an older version.
        let newest_version = Self::with_id(&self.pill, self.id());
        let result = newest_version.ask_with_limit(ANSWER_TIME_LIMIT, question, details).and_then(|answer| {
            read_answer(&answer)
                .ok_or_else(|| ProviderError::Failed(format!("the answer to \"{question}\" can't be used")))
        });
        result.inspect_err(|reason| eprintln!("{}: {reason}", self.id()))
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
        let output = self
            .run_program(&Json::Object(message).to_string(), time_limit)
            .map_err(ProviderError::Failed)?;
        let answer: Json = serde_json::from_slice(&output)
            .map_err(|e| ProviderError::Failed(format!("the answer isn't JSON: {e}")))?;
        match answer.get("error") {
            Some(reason) => {
                let reason_text = reason.as_str().map_or_else(|| reason.to_string(), Into::into);
                Err(ProviderError::Refused {
                    reason: reason_text,
                    is_outside_area: answer["outside"] == Json::Bool(true),
                })
            }
            None => Ok(answer),
        }
    }

    fn run_program(&self, question: &str, time_limit: Duration) -> Result<Vec<u8>, String> {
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
        let result = write_and_read(&mut child, question, time_limit);
        // A program that said nothing gets a moment to end by itself, so that its status says why.
        for _ in 0..20 {
            if has_ended(&child) || result.as_ref().map_or(true, |bytes| !bytes.is_empty()) {
                break;
            }
            thread::sleep(Duration::from_millis(10));
        }
        kill_group(&child);
        let status = child.wait().map_err(|e| e.to_string())?;
        let output = result?;
        if output.is_empty() && !status.success() {
            return Err(format!("it ended with {status}"));
        }
        Ok(output)
    }
}

/// Shows under ⚠ when the user has chosen a provider that isn't there, such as a misspelled one.
#[derive(Default)]
pub struct MissingProviders(BTreeMap<String, String>);

impl MissingProviders {
    /// Takes the entries that have chosen a provider that isn't there, each with the text to show. This is
    /// called each time something has happened, and tells the bar only what has changed.
    pub fn report(&mut self, bar: &Bar, missing_texts: BTreeMap<String, String>) -> io::Result<()> {
        for (instance, text) in
            missing_texts.iter().filter(|(instance, text)| self.0.get(*instance) != Some(*text))
        {
            bar.report_problems(instance, vec![text.clone()])?;
        }
        for instance in self.0.keys().filter(|entry| !missing_texts.contains_key(*entry)) {
            bar.report_problems(instance, Vec::new())?;
        }
        self.0 = missing_texts;
        Ok(())
    }
}

/// Writes the question and reads the answer, until the program has closed its output or the time is up.
fn write_and_read(child: &mut Child, question: &str, time_limit: Duration) -> Result<Vec<u8>, String> {
    let (Some(mut stdin), Some(stdout)) = (child.stdin.take(), child.stdout.take()) else {
        return Err("it has no input or output".into());
    };
    let question = question.to_owned();
    thread::spawn(move || {
        // A program that doesn't need the question may end without reading it.
        if let Err(e) = stdin.write_all(question.as_bytes())
            && e.kind() != io::ErrorKind::BrokenPipe
        {
            eprintln!("the question couldn't be written: {e}");
        }
    });
    let (output_sender, output_receiver) = mpsc::channel();
    thread::spawn(move || {
        let mut output = Vec::new();
        let read_result = stdout.take(MAX_ANSWER_BYTES + 1).read_to_end(&mut output);
        _ = output_sender.send(read_result.map(|_| output));
    });
    match output_receiver.recv_timeout(time_limit) {
        Ok(Ok(output)) if output.len() as u64 > MAX_ANSWER_BYTES => Err("the answer is too long".into()),
        Ok(result) => result.map_err(|e| e.to_string()),
        Err(_) => Err(format!("there was no answer in {} seconds", time_limit.as_secs())),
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
        assert_eq!(refused, Err(ProviderError::Refused { reason: "far away".into(), is_outside_area: true }));
    }

    #[test]
    fn what_goes_wrong_is_said() {
        let assert_fails = |script: &str, expected_reason: &str| {
            let problem = ask(script).expect_err(script).to_string();
            assert!(problem.contains(expected_reason), "{script}: {problem}");
        };
        assert_fails("exit 3", "ended with");
        assert_fails("echo hello", "isn't JSON");
        assert_fails("true", "isn't JSON");
        assert_fails("head -c 5000000 /dev/zero", "too long");
        let started_at = Instant::now();
        // The second one keeps the output open after the program itself has ended.
        assert_fails("sleep 9", "no answer");
        assert_fails("sleep 9 & echo '{}'", "no answer");
        assert!(started_at.elapsed() < Duration::from_secs(4), "{:?}", started_at.elapsed());
        let missing = Provider { pill: "test".into(), manifest: providers::Provider::missing("gone") };
        assert!(missing.is_missing() && missing.ask("sky", Json::Null, |_| Some(())).is_err());
    }
}
