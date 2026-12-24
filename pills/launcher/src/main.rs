//! The launcher. It finds apps, does maths, opens websites, searches the web, and has emoji, symbols and the
//! clipboard history.
//!
//! When the user points at the pill, it shows a field that is ready to type in. Typing or a click opens the
//! whole launcher.

mod apps;
mod clips;
mod maths;
mod symbols;
mod view;
mod web;

use apps::App;
use clips::Clip;
use ostrobar_pill::{
    Bar, Program, RuntimeFolder, SentViews, Settings, Start, Texts, Work, clipboard, file, load_texts, now,
    run, text_setting,
};
use ostrobar_protocol::{
    message::{Place, PointerButton, Surroundings, ToPill, Value},
    node::Kind,
    view::{Part, View},
};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, HashMap},
    io,
    path::PathBuf,
    process::ExitCode,
};
use symbols::Symbols;

/// How long the tab shows a ✓ after something was copied, in milliseconds.
const COPIED: i64 = 1400;
/// How long the symbols stay in memory after the card has closed, in milliseconds.
const SYMBOLS_STAY: i64 = 120_000;
/// How many of the last copied characters are remembered.
const RECENT: usize = 48;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tab {
    Apps,
    Emoji,
    Symbols,
    Kaomoji,
    Clipboard,
}

const TABS: [Tab; 5] = [Tab::Apps, Tab::Emoji, Tab::Symbols, Tab::Kaomoji, Tab::Clipboard];

impl Tab {
    fn name(self) -> &'static str {
        match self {
            Self::Apps => "apps",
            Self::Emoji => "emoji",
            Self::Symbols => "symbols",
            Self::Kaomoji => "kaomoji",
            Self::Clipboard => "clipboard",
        }
    }

    fn named(name: &str) -> Option<Self> {
        TABS.into_iter().find(|tab| tab.name() == name)
    }

    fn has_symbols(self) -> bool {
        matches!(self, Self::Emoji | Self::Symbols | Self::Kaomoji)
    }

    fn step(self, by: usize) -> Self {
        let at = TABS.iter().position(|tab| *tab == self).unwrap_or_default();
        TABS[(at + by) % TABS.len()]
    }
}

/// What the pill remembers about the user.
#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct Kept {
    /// How many times each app has been started, by the app's id.
    launches: BTreeMap<String, u32>,
    /// The copied characters, with the latest first.
    recent: Vec<String>,
}

/// The result of work that was done on another thread.
enum Done {
    Apps(Vec<App>),
    /// An expression and its answer.
    Answer(String, String),
    Symbols(Symbols),
    Clips(Vec<Clip>),
    /// The files of the pictures, by the ids of their clipboard entries. The number tells which opening of
    /// the card they were made for.
    Pictures(u64, HashMap<String, PathBuf>),
}

struct Launcher {
    surroundings: Surroundings,
    words: Texts,
    /// Each entry's browser and search address.
    entries: BTreeMap<String, (String, String)>,
    file: PathBuf,
    kept: Kept,
    work: Work<Done>,
    apps: Vec<App>,
    /// The list of apps is being read again.
    looking: bool,
    /// The last expression that was worked out, and its answer.
    answer: (String, String),
    working_out: bool,
    symbols: Option<Symbols>,
    loading_symbols: bool,
    /// When the symbols are dropped from memory. None if that isn't planned.
    drop_symbols: Option<i64>,
    clips: Option<Vec<Clip>>,
    pictures: HashMap<String, PathBuf>,
    shelf: RuntimeFolder,
    opening: u64,
    open: Option<(Place, Part)>,
    tab: Tab,
    typed: String,
    /// The text that the pill itself has put in the field. What the user types there is kept by the bar.
    put: String,
    /// How many times the pill has put a text in the field. Each time makes a new field with an id of its
    /// own.
    puts: u64,
    /// The id of the item that the user has moved to in the list. It is empty while that is still the first
    /// one.
    at: String,
    first: Option<String>,
    /// Something was copied, and the tab shows that until this time.
    copied: Option<i64>,
    sent: SentViews,
}

fn main() -> ExitCode {
    run::<Launcher>()
}

impl Program for Launcher {
    fn start(bar: &Bar, Start { instances, surroundings, folder, waker }: Start) -> io::Result<Self> {
        bar.hello(&["toggle", "mode", "search"], Vec::new())?;
        let file = folder.join("launcher.json");
        let mut pill = Self {
            words: load_texts(&surroundings),
            surroundings,
            entries: entries(&instances),
            kept: file::read(&file),
            file,
            work: Work::new(waker),
            apps: Vec::new(),
            looking: false,
            answer: Default::default(),
            working_out: false,
            symbols: None,
            loading_symbols: false,
            drop_symbols: None,
            clips: None,
            pictures: HashMap::new(),
            shelf: RuntimeFolder::new("launcher"),
            opening: 0,
            open: None,
            tab: Tab::Apps,
            typed: String::new(),
            put: String::new(),
            puts: 0,
            at: String::new(),
            first: None,
            copied: None,
            sent: SentViews::default(),
        };
        pill.find_apps();
        pill.show(bar)?;
        Ok(pill)
    }

    fn handle_message(&mut self, bar: &Bar, message: ToPill) -> io::Result<()> {
        match message {
            ToPill::Settings { instances } => {
                self.entries = entries(&instances);
                self.sent.retain_entries(&instances);
            }
            ToPill::Surroundings { surroundings } => {
                if surroundings.language != self.surroundings.language {
                    self.symbols = None;
                }
                self.words = load_texts(&surroundings);
                self.surroundings = surroundings;
            }
            ToPill::Prepare { .. } => self.find_apps(),
            ToPill::Opened { place, part, .. } => {
                if self.open.is_none() {
                    self.opening += 1;
                    self.find_apps();
                }
                self.open = Some((place, part));
                self.load();
            }
            ToPill::Closed { place, .. } => {
                if self.open.as_ref().is_some_and(|(open, _)| *open == place) {
                    self.closed();
                }
            }
            ToPill::Click { place, button: PointerButton::Right } => {
                return self.toggle(bar, place, Some(Tab::Emoji));
            }
            ToPill::Call { request, command, args } => return self.call(bar, request, &command, &args),
            ToPill::Action { place, action, value } => {
                let text = if let Some(Value::Text(text)) = value { text } else { String::new() };
                match action.as_str() {
                    "typed" => return self.type_in(bar, text),
                    "take" => return self.take(bar, place, &text),
                    "at" => return self.stand(bar, text),
                    // While the user only points at the pill, there is no list. Take the item that would be
                    // first in it.
                    "enter" => {
                        if let Some(first) = self.found().first().map(|item| item.id.clone()) {
                            return self.take(bar, place, &first);
                        }
                    }
                    _ => {
                        if let Some(tab) = action.strip_prefix("tab:").and_then(Tab::named) {
                            self.go_to(tab);
                        }
                        // The bar turns off a chip that is pressed while it is on. Send the card again to
                        // show it correctly.
                        self.sent.forget(Part::Full);
                    }
                }
            }
            ToPill::Key { action, .. } => match action.as_str() {
                "launcher.nextTab" => self.go_to(self.tab.step(1)),
                "launcher.previousTab" => self.go_to(self.tab.step(TABS.len() - 1)),
                "launcher.removeClip" => self.remove(),
                _ => {}
            },
            ToPill::Forget => {
                self.kept = Kept::default();
                self.keep();
            }
            _ => return Ok(()),
        }
        self.show(bar)
    }

    fn update(&mut self, bar: &Bar) -> io::Result<()> {
        // `handle_message` already shows the changes from a message. Doing it here too would build the whole list twice
        // for each key.
        if self.look() { self.show(bar) } else { Ok(()) }
    }

    fn next_wake(&self) -> Option<i64> {
        [self.copied, self.drop_symbols].into_iter().flatten().min()
    }
}

/// Removes the pill's files when it ends, so that pictures from the clipboard don't stay behind.
impl Drop for Launcher {
    fn drop(&mut self) {
        self.shelf.clear();
    }
}

fn entries(instances: &BTreeMap<String, Settings>) -> BTreeMap<String, (String, String)> {
    let text = |settings, key| text_setting(settings, key).trim().to_owned();
    let entry = |settings| (text(settings, "browser"), text(settings, "search"));
    instances.iter().map(|(name, settings)| (name.clone(), entry(settings))).collect()
}

impl Launcher {
    /// Handles work that has finished and things whose time has come. Returns false if there is nothing new
    /// to show.
    fn look(&mut self) -> bool {
        let mut some = false;
        while let Some(done) = self.work.take_result() {
            some = true;
            match done {
                Done::Apps(apps) => (self.apps, self.looking) = (apps, false),
                Done::Answer(expression, answer) => {
                    self.answer = (expression, answer);
                    self.working_out = false;
                    self.work_out();
                }
                Done::Symbols(symbols) => (self.symbols, self.loading_symbols) = (Some(symbols), false),
                Done::Clips(clips) if self.tab == Tab::Clipboard && self.open.is_some() => {
                    self.draw_pictures(clips.clone());
                    self.clips = Some(clips);
                }
                Done::Pictures(opening, pictures) if opening == self.opening && self.open.is_some() => {
                    self.pictures = pictures;
                }
                // The card was closed in the meantime, so its pictures must not stay behind.
                Done::Pictures(..) if self.open.is_none() => self.shelf.clear(),
                Done::Clips(_) | Done::Pictures(..) => {}
            }
        }
        some |= self.copied.take_if(|until| *until <= now()).is_some();
        if self.drop_symbols.take_if(|at| *at <= now()).is_some() {
            self.symbols = None;
        }
        some
    }

    fn find_apps(&mut self) {
        if !self.looking {
            self.looking = true;
            self.work.start(|| Done::Apps(apps::all()));
        }
    }

    /// Works out what is typed, if it is maths. Only one expression is worked out at a time. If the text
    /// changes meanwhile, the new one comes next.
    fn work_out(&mut self) {
        let Some(expression) = maths::expression(&self.typed).filter(|_| self.tab == Tab::Apps) else {
            return;
        };
        if self.working_out || self.answer.0 == expression {
            return;
        }
        self.working_out = true;
        let expression = expression.to_owned();
        self.work.start(move || {
            let answer = maths::work_out(&expression);
            Done::Answer(expression, answer)
        });
    }

    /// Loads what the current tab needs.
    fn load(&mut self) {
        if self.tab.has_symbols() {
            self.drop_symbols = None;
            if self.symbols.is_none() && !self.loading_symbols {
                self.loading_symbols = true;
                let language = self.surroundings.language.clone();
                self.work.start(move || Done::Symbols(Symbols::load(&language)));
            }
        } else if self.tab == Tab::Clipboard && self.clips.is_none() {
            self.work.start(|| Done::Clips(clips::all()));
        }
    }

    fn loading(&self) -> bool {
        self.tab.has_symbols() && self.symbols.is_none() || self.tab == Tab::Clipboard && self.clips.is_none()
    }

    fn draw_pictures(&self, clips: Vec<Clip>) {
        let (shelf, opening) = (self.shelf.clone(), self.opening);
        self.work.start(move || Done::Pictures(opening, clips::pictures(&clips, &shelf, opening)));
    }

    /// Resets everything, so that the launcher starts from the beginning the next time. The clipboard history
    /// isn't kept.
    fn closed(&mut self) {
        self.open = None;
        self.tab = Tab::Apps;
        self.put.clear();
        self.typed.clear();
        self.at.clear();
        self.clips = None;
        self.pictures.clear();
        self.shelf.clear();
        self.answer = Default::default();
        if self.symbols.is_some() || self.loading_symbols {
            self.drop_symbols = Some(now() + SYMBOLS_STAY);
        }
    }

    fn go_to(&mut self, tab: Tab) {
        if tab != self.tab {
            self.tab = tab;
            self.at.clear();
            // The clipboard history is read again each time its tab opens.
            self.clips = None;
            if self.open.is_some() {
                self.load();
                self.work_out();
            }
        }
    }

    fn type_in(&mut self, bar: &Bar, text: String) -> io::Result<()> {
        self.typed = text;
        self.at.clear();
        if let Some(rest) = self.typed.strip_prefix(':').filter(|_| self.tab == Tab::Apps) {
            let rest = rest.to_owned();
            self.go_to(Tab::Emoji);
            return self.put_in(bar, rest);
        }
        self.work_out();
        self.show(bar)
    }

    /// Puts another text in the field. This makes a new field, because the bar keeps what is typed in the old
    /// one.
    fn put_in(&mut self, bar: &Bar, text: String) -> io::Result<()> {
        self.puts += 1;
        (self.put, self.typed) = (text.clone(), text);
        self.work_out();
        self.show(bar)
    }

    /// The user has moved to another item in the list. Only the line at the bottom of the card changes.
    fn stand(&mut self, bar: &Bar, at: String) -> io::Result<()> {
        self.at = at;
        let foot = self.foot();
        self.sent.update(bar, Part::Full, &foot)
    }

    fn take(&mut self, bar: &Bar, place: Place, id: &str) -> io::Result<()> {
        let (browser, search) = self.entries.get(&place.instance).cloned().unwrap_or_default();
        match (self.tab, id) {
            (Tab::Apps, id) if is_answer(id) => self.copy(self.answer.1.clone()),
            (Tab::Apps, "url") => {
                web::address(&self.typed).iter().for_each(|address| web::open(address, &browser));
            }
            (Tab::Apps, "web") => web::search(&self.typed, &browser, &search),
            (Tab::Apps, id) => {
                let app = self.apps.iter().find(|app| id.strip_prefix("app:") == Some(app.id.as_str()));
                if let Some(app) = app {
                    app.start();
                    *self.kept.launches.entry(app.id.clone()).or_default() += 1;
                    self.keep();
                }
            }
            (Tab::Clipboard, id) => {
                if let Some(clip) = self.clips.iter().flatten().find(|clip| clip.id == id) {
                    clip.copy();
                    self.copied = Some(now() + COPIED);
                }
            }
            (_, symbol) => {
                self.copy(symbol.into());
                self.kept.recent.retain(|one| one != symbol);
                self.kept.recent.insert(0, symbol.into());
                self.kept.recent.truncate(RECENT);
                self.keep();
            }
        }
        bar.close(&place)?;
        self.show(bar)
    }

    fn copy(&mut self, text: String) {
        clipboard::copy_text(text);
        self.copied = Some(now() + COPIED);
    }

    /// Removes the selected entry from the clipboard history. The one after it is selected instead.
    fn remove(&mut self) {
        let found = self.found();
        let Some(clips) = self.clips.as_mut().filter(|_| self.tab == Tab::Clipboard) else { return };
        let at = found.iter().position(|item| item.id == self.at).unwrap_or_default();
        let Some(id) = found.get(at).map(|item| item.id.clone()) else { return };
        if let Some(i) = clips.iter().position(|clip| clip.id == id) {
            let clip = clips.remove(i);
            if let Some(file) = self.pictures.remove(&id) {
                // The file may already be gone if the card has been closed.
                let _ = std::fs::remove_file(file);
            }
            self.at = found
                .get(at + 1)
                .or(at.checked_sub(1).and_then(|at| found.get(at)))
                .map(|item| item.id.clone())
                .unwrap_or_default();
            std::thread::spawn(move || clip.delete());
        }
    }

    fn keep(&self) {
        file::save(&self.file, &self.kept);
    }

    /// Opens the launcher on a tab. If that tab is already open, the launcher is closed.
    fn toggle(&mut self, bar: &Bar, place: Place, tab: Option<Tab>) -> io::Result<()> {
        if let Some((open, Part::Full)) = &self.open
            && tab.is_none_or(|tab| tab == self.tab)
        {
            return bar.close(open);
        }
        self.go_to(tab.unwrap_or(self.tab));
        self.show(bar)?;
        bar.open(place, Part::Full)
    }

    fn call(&mut self, bar: &Bar, request: u64, command: &str, args: &[String]) -> io::Result<()> {
        let Some(instance) = self.entries.keys().next() else {
            return bar.reply(request, false, "");
        };
        let place = Place::of(instance.clone());
        match (command, args) {
            ("toggle", []) => self.toggle(bar, place, None)?,
            ("mode", [name]) => match Tab::named(name) {
                Some(tab) => self.toggle(bar, place, Some(tab))?,
                None => {
                    let all = TABS.map(Tab::name).join(", ");
                    return bar.reply(request, false, format!("\"{name}\" is none of {all}"));
                }
            },
            ("search", [_, ..]) => {
                self.at.clear();
                self.put_in(bar, args.join(" "))?;
                bar.open(place, Part::Full)?;
            }
            _ => return bar.reply(request, false, "toggle, mode <tab> or search <text>"),
        }
        bar.reply(request, true, "")
    }

    fn show(&mut self, bar: &Bar) -> io::Result<()> {
        let full = self.full();
        self.first = first(&full);
        // The line at the bottom depends on which item is first, so the card is built again now that this is
        // known.
        let full = if self.at.is_empty() { self.full() } else { full };
        let views = [(Part::Tab, self.tab_view()), (Part::Peek, self.peek()), (Part::Full, full)];
        for instance in self.entries.keys() {
            self.sent.show(bar, &Place::of(instance.clone()), views.clone())?;
        }
        Ok(())
    }
}

/// Returns the id of an answer. Each answer has its own, because a screen reader is told about the first item
/// when its id changes.
fn answer_id(answer: &str) -> String {
    format!("answer:{answer}")
}

fn is_answer(id: &str) -> bool {
    id.starts_with("answer:")
}

/// Returns the id of the first item in the list.
fn first(view: &View) -> Option<String> {
    let found = view.root.children().iter().find_map(|node| match &node.kind {
        Kind::Choices { items, .. } => items.first(),
        _ => None,
    });
    found.map(|item| item.id.clone())
}
