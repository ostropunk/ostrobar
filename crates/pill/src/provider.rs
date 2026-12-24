//! Asks the user's own providers of data, which are programs: docs/reference/providers.md. A program is run
//! once for each question.

use crate::Bar;
use ostrobar_core::{
    folders::Folders,
    providers::{self, API},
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
const PATIENCE: Duration = Duration::from_secs(20);
/// The most that is read of an answer, in bytes.
const MOST: u64 = 4 * 1024 * 1024;

/// How long what was read about a provider is used before it is read again.
const FRESH: Duration = Duration::from_secs(3);

/// One of the user's own providers. A version of it is kept for as long as the pill runs, and there is a new
/// one when the user has changed `Provider.json`.
#[derive(Debug, PartialEq, Eq)]
pub struct Provider {
    pill: String,
    of: providers::Provider,
}

/// Why a provider gave no answer.
#[derive(Debug, PartialEq, Eq)]
pub enum Trouble {
    Failed(String),
    /// The program's own words, and whether the place is outside the area that it covers.
    Refused(String, bool),
}

impl fmt::Display for Trouble {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (Self::Failed(why) | Self::Refused(why, _)) = self;
        f.write_str(why)
    }
}

/// The newest version of each provider, and when it was read.
static READ: Mutex<BTreeMap<String, (Instant, &'static Provider)>> = Mutex::new(BTreeMap::new());

impl Provider {
    /// Lists the user's providers for this pill.
    pub fn all(pill: &str) -> Vec<&'static Self> {
        let Ok(folders) = Folders::of_this_program() else { return Vec::new() };
        providers::all(&folders, pill).into_iter().map(|one| Self::kept(pill, one)).collect()
    }

    /// Returns the provider that the user has chosen in the config. If it isn't there, the result has no
    /// program and never answers, but it is there as soon as the user has put it in its folder.
    pub fn chosen(pill: &str, id: &str) -> &'static Self {
        let before = READ.lock().unwrap_or_else(PoisonError::into_inner).get(id).copied();
        if let Some((_, before)) = before.filter(|(read, _)| read.elapsed() < FRESH) {
            return before;
        }
        let there = Folders::of_this_program().and_then(|folders| providers::read(&folders, pill, id));
        let there = there.unwrap_or_else(|why| {
            if before.is_none_or(|(_, before)| !before.is_missing()) {
                eprintln!("{why}");
            }
            providers::Provider::missing(id)
        });
        Self::kept(pill, there)
    }

    /// Keeps a provider for as long as the pill runs. A version that is the same as before isn't kept again.
    fn kept(pill: &str, of: providers::Provider) -> &'static Self {
        let mut read = READ.lock().unwrap_or_else(PoisonError::into_inner);
        let id = of.id.clone();
        let before = read.get(&id).map(|(_, before)| *before).filter(|before| before.of == of);
        let one = before.unwrap_or_else(|| Box::leak(Box::new(Self { pill: pill.into(), of })));
        read.insert(id, (Instant::now(), one));
        one
    }

    /// Whether the user has chosen it although it isn't there, or can't be used.
    pub fn is_missing(&self) -> bool {
        self.of.program.is_empty()
    }

    pub fn id(&self) -> &str {
        &self.of.id
    }

    pub fn name(&self) -> &str {
        &self.of.name
    }

    /// Returns where the data comes from, each with the address of a page or an empty text.
    pub fn credits(&self) -> impl Iterator<Item = (&str, &str)> {
        self.of.credits.iter().map(|(said, link)| (said.as_str(), link.as_str()))
    }

    pub fn plans_trips(&self) -> bool {
        self.of.plans_trips
    }

    /// Asks a question and waits for the answer, which `read` turns into what the pill uses. `with` has what
    /// the question is about, as an object. The reason for a failure is written to the log. This takes a
    /// while, so don't call it on the pill's main thread.
    pub fn ask<T>(
        &self,
        question: &str,
        with: Json,
        read: impl Fn(&Json) -> Option<T>,
    ) -> Result<T, Trouble> {
        // The pill may still have an older version.
        let newest = Self::chosen(&self.pill, self.id());
        let given = newest.ask_within(PATIENCE, question, with).and_then(|answer| {
            read(&answer)
                .ok_or_else(|| Trouble::Failed(format!("the answer to \"{question}\" can't be used")))
        });
        given.inspect_err(|why| eprintln!("{}: {why}", self.id()))
    }

    fn ask_within(&self, patience: Duration, ask: &str, with: Json) -> Result<Json, Trouble> {
        let mut asked = Map::from_iter([("api".to_owned(), API.into()), ("ask".to_owned(), ask.into())]);
        if let Json::Object(with) = with {
            asked.extend(with);
        }
        let said = self.run(&Json::Object(asked).to_string(), patience).map_err(Trouble::Failed)?;
        let answer: Json = serde_json::from_slice(&said)
            .map_err(|e| Trouble::Failed(format!("the answer isn't JSON: {e}")))?;
        match answer.get("error") {
            Some(why) => {
                let why = why.as_str().map_or_else(|| why.to_string(), Into::into);
                Err(Trouble::Refused(why, answer["outside"] == Json::Bool(true)))
            }
            None => Ok(answer),
        }
    }

    fn run(&self, question: &str, patience: Duration) -> Result<Vec<u8>, String> {
        let Some((program, args)) = self.of.program.split_first() else {
            return Err("there is no such provider".into());
        };
        let mut command = Command::new(program);
        command.args(args).stdin(Stdio::piped()).stdout(Stdio::piped());
        if let Some(folder) =
            self.of.program.last().filter(|file| file.is_absolute()).and_then(|file| file.parent())
        {
            command.current_dir(folder);
        }
        // With a group of its own, everything that the program has started can be stopped with it.
        let mut child = command.process_group(0).spawn().map_err(|e| format!("it can't be started: {e}"))?;
        let given = talk(&mut child, question, patience);
        // A program that said nothing gets a moment to end by itself, so that its status says why.
        for _ in 0..20 {
            if has_ended(&child) || given.as_ref().map_or(true, |given| !given.is_empty()) {
                break;
            }
            thread::sleep(Duration::from_millis(10));
        }
        stop(&child);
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
pub struct Missing(BTreeMap<String, String>);

impl Missing {
    /// Takes the entries that have chosen a provider that isn't there, each with the text to show. This is
    /// called each time something has happened, and tells the bar only what has changed.
    pub fn tell(&mut self, bar: &Bar, now: BTreeMap<String, String>) -> io::Result<()> {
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
fn talk(child: &mut Child, question: &str, patience: Duration) -> Result<Vec<u8>, String> {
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
        let read = from.take(MOST + 1).read_to_end(&mut given);
        _ = tell.send(read.map(|_| given));
    });
    match told.recv_timeout(patience) {
        Ok(Ok(given)) if given.len() as u64 > MOST => Err("the answer is too long".into()),
        Ok(given) => given.map_err(|e| e.to_string()),
        Err(_) => Err(format!("there was no answer in {} seconds", patience.as_secs())),
    }
}

/// Whether the program has ended. It isn't waited for, so that its number can't be given to another program
/// before `stop`.
fn has_ended(child: &Child) -> bool {
    let options = WaitIdOptions::EXITED | WaitIdOptions::NOHANG | WaitIdOptions::NOWAIT;
    let pid = i32::try_from(child.id()).ok().and_then(Pid::from_raw);
    pid.is_none_or(|pid| !matches!(waitid(WaitId::Pid(pid), options), Ok(None)))
}

/// Stops the program and everything that it has started, if they are still running.
fn stop(child: &Child) {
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
            of: providers::Provider { program, ..providers::Provider::missing("test") },
        }
    }

    fn ask(script: &str) -> Result<Json, Trouble> {
        provider(script).ask_within(Duration::from_secs(1), "sky", json!({ "lat": 1.5 }))
    }

    #[test]
    fn a_question_and_its_answer() {
        assert_eq!(ask("cat"), Ok(json!({ "api": 1, "ask": "sky", "lat": 1.5 })));
        assert_eq!(ask("echo '{}'; exit 3"), Ok(json!({})), "what it said counts");
        let refused = ask(r#"echo '{"error": "far away", "outside": true}'"#);
        assert_eq!(refused, Err(Trouble::Refused("far away".into(), true)));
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
        let missing = Provider { pill: "test".into(), of: providers::Provider::missing("gone") };
        assert!(missing.is_missing() && missing.ask("sky", Json::Null, |_| Some(())).is_err());
    }
}
