//! For pills in Rust: the connection to the bar, and the pill's words.
//!
//! ```no_run
//! # fn main() -> std::io::Result<()> {
//! let mut bar = ostrobar_pill::Bar::connect();
//! while let Some(message) = bar.next()? {
//!     // a Hello first: answer it with bar.hello(&[], vec![]), then bar.send(…) a tab for each instance
//! }
//! # Ok(())
//! # }
//! ```

use ostrobar_core::{folders, language::Language, text};
use ostrobar_protocol::{
    API,
    message::{FromPill, Receiver, ToPill},
};
use std::{
    io::{self, BufRead, Write},
    path::Path,
};

/// A language's words ([`words`]), and what's put into them.
pub use ostrobar_core::{language::Language as Words, problem::Say};

/// An entry's settings in config.json, the defaults filled in.
pub type Settings = ostrobar_core::Object;

/// The bar, over this program's own input and output. So nothing else may be printed: say it on
/// stderr, and it's in the bar's log.
#[derive(Debug)]
pub struct Bar {
    from: io::StdinLock<'static>,
}

impl Bar {
    pub fn connect() -> Self {
        Self { from: io::stdin().lock() }
    }

    /// The next message; none when the bar has closed, or asks the pill to end. A ping is answered here.
    /// (Not an iterator: it can fail.)
    #[allow(clippy::should_implement_trait)]
    pub fn next(&mut self) -> io::Result<Option<ToPill>> {
        let mut line = String::new();
        loop {
            line.clear();
            if self.from.read_line(&mut line)? == 0 {
                return Ok(None);
            }
            match serde_json::from_str(&line) {
                Ok(ToPill::Bye) => return Ok(None),
                Ok(ToPill::Ping { request }) => self.send(&FromPill::Pong { request })?,
                Ok(ToPill::Unknown) => {}
                Ok(message) => return Ok(Some(message)),
                Err(e) => eprintln!("a message from the bar that can't be read: {e}"),
            }
        }
    }

    pub fn send(&self, message: &FromPill) -> io::Result<()> {
        let mut to = io::stdout().lock();
        serde_json::to_writer(&mut to, message)?;
        to.write_all(b"\n")?;
        to.flush()
    }

    /// The answer to the bar's own hello: the pill's commands from outside (`ostrobar-rs <pill> <command>`), and
    /// what it takes from other pills and answers them.
    pub fn hello(&self, commands: &[&str], receivers: Vec<Receiver>) -> io::Result<()> {
        let commands = commands.iter().map(|c| (*c).to_owned()).collect();
        self.send(&FromPill::Hello { api: API, commands, receivers, manages: false })
    }

    /// The same, for a pill that manages the bar: it may [`FromPill::Manage`], and hears [`ToPill::Changed`].
    pub fn hello_as_manager(&self, commands: &[&str]) -> io::Result<()> {
        let commands = commands.iter().map(|c| (*c).to_owned()).collect();
        self.send(&FromPill::Hello { api: API, commands, receivers: Vec::new(), manages: true })
    }

    /// The answer to a command.
    pub fn reply(&self, request: u64, ok: bool, text: impl Into<String>) -> io::Result<()> {
        self.send(&FromPill::Reply { request, ok, text: text.into() })
    }
}

/// The pill's words in a language, from its `languages/`: [`Language::t`] by key, English for what's missing.
/// (The bar starts a pill in its own folder.)
pub fn words(code: &str) -> Language {
    let file = |code: &str| {
        let path = Path::new("languages").join(format!("{code}.json"));
        let text = folders::read(&path).ok().flatten()?;
        let file = text::read(&text).ok().and_then(|v| v.as_object().cloned());
        if file.is_none() {
            eprintln!("{}: can't be read", path.display());
        }
        file
    };
    let english = file("en").unwrap_or_default();
    Language::new(code, &file(code).unwrap_or_default(), &english)
}
