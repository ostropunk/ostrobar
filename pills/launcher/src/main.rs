//! The launcher: apps, maths, websites, web search, emoji and symbols, the clipboard history. Hovered it's a field, ready
//! to be typed in; that, or a click, opens all of it.

mod apps;
mod clips;
mod maths;
mod symbols;
mod view;
mod web;

use apps::App;
use clips::Clip;
use ostrobar_pill::{
    Bar, Program, Sent, Settings, Shelf, Start, Words, Work, file, launch_with, now, run, text_of, words,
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

/// ✓ on the tab after something's been copied, and how long the symbols stay after the card has closed (ms).
const COPIED: i64 = 1400;
const SYMBOLS_STAY: i64 = 120_000;
/// The characters copied last: this many are kept.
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

/// What it keeps about the user.
#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct Kept {
    /// An app's id → how many times it's been started.
    launches: BTreeMap<String, u32>,
    /// The characters copied, the last first.
    recent: Vec<String>,
}

/// What took a while, and is done.
enum Done {
    Apps(Vec<App>),
    /// An expression, and its answer.
    Answer(String, String),
    Symbols(Symbols),
    Clips(Vec<Clip>),
    /// Of the opening with this number: the pictures there are, by the entry's id.
    Pictures(u64, HashMap<String, PathBuf>),
}

struct Launcher {
    surroundings: Surroundings,
    words: Words,
    /// Each entry's browser and where it searches.
    entries: BTreeMap<String, (String, String)>,
    file: PathBuf,
    kept: Kept,
    work: Work<Done>,
    apps: Vec<App>,
    /// Looked for again now.
    looking: bool,
    /// What the answer is to, and the answer.
    answer: (String, String),
    working_out: bool,
    symbols: Option<Symbols>,
    loading_symbols: bool,
    /// Let go of then.
    drop_symbols: Option<i64>,
    clips: Option<Vec<Clip>>,
    pictures: HashMap<String, PathBuf>,
    shelf: Shelf,
    opening: u64,
    open: Option<(Place, Part)>,
    tab: Tab,
    typed: String,
    /// What the pill itself has put in the field: what's typed there is the bar's to keep.
    put: String,
    /// And how many times: each is a field of its own.
    puts: u64,
    /// The one the keys came to; "": the first still.
    at: String,
    first: Option<String>,
    /// Something was copied: until then the tab says so.
    copied: Option<i64>,
    sent: Sent,
}

fn main() -> ExitCode {
    run::<Launcher>()
}

impl Program for Launcher {
    fn start(bar: &Bar, Start { instances, surroundings, folder, waker }: Start) -> io::Result<Self> {
        bar.hello(&["toggle", "mode", "search"], Vec::new())?;
        let file = folder.join("launcher.json");
        let mut pill = Self {
            words: words(&surroundings),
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
            shelf: Shelf::new("launcher"),
            opening: 0,
            open: None,
            tab: Tab::Apps,
            typed: String::new(),
            put: String::new(),
            puts: 0,
            at: String::new(),
            first: None,
            copied: None,
            sent: Sent::default(),
        };
        pill.find_apps();
        pill.show(bar)?;
        Ok(pill)
    }

    fn hear(&mut self, bar: &Bar, message: ToPill) -> io::Result<()> {
        match message {
            ToPill::Settings { instances } => {
                self.entries = entries(&instances);
                self.sent.retain_entries(&instances);
            }
            ToPill::Surroundings { surroundings } => {
                if surroundings.language != self.surroundings.language {
                    self.symbols = None;
                }
                self.words = words(&surroundings);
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
                    // (hovered: there's no list yet, so it's the one that would be first)
                    "enter" => {
                        if let Some(first) = self.found().first().map(|item| item.id.clone()) {
                            return self.take(bar, place, &first);
                        }
                    }
                    _ => {
                        if let Some(tab) = action.strip_prefix("tab:").and_then(Tab::named) {
                            self.go_to(tab);
                        }
                        // (a chip that's pressed while it's on goes off in the bar: it's shown again)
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

    fn follow(&mut self, bar: &Bar) -> io::Result<()> {
        // (a message is shown as it's heard: all there is to choose from isn't made again for each key)
        if self.look() { self.show(bar) } else { Ok(()) }
    }

    fn wakes(&self) -> Option<i64> {
        [self.copied, self.drop_symbols].into_iter().flatten().min()
    }
}

/// Neither the clipboard's pictures nor anything else stays on the disk.
impl Drop for Launcher {
    fn drop(&mut self) {
        self.shelf.clear();
    }
}

fn entries(instances: &BTreeMap<String, Settings>) -> BTreeMap<String, (String, String)> {
    let text = |settings, key| text_of(settings, key).trim().to_owned();
    let entry = |settings| (text(settings, "browser"), text(settings, "search"));
    instances.iter().map(|(name, settings)| (name.clone(), entry(settings))).collect()
}

impl Launcher {
    /// What's done since, and what it's time for; false: nothing.
    fn look(&mut self) -> bool {
        let mut some = false;
        while let Some(done) = self.work.take() {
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
                // (closed meanwhile: nothing of it stays)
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

    /// One at a time: what's typed meanwhile is worked out after.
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

    /// What its page needs.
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

    /// The next time it opens, it starts anew. The clipboard's history isn't kept.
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
            // (read anew each time it's gone to)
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

    /// Another text in the field: a new one, as what's typed in the one that's there is the bar's to keep.
    fn put_in(&mut self, bar: &Bar, text: String) -> io::Result<()> {
        self.puts += 1;
        (self.put, self.typed) = (text.clone(), text);
        self.work_out();
        self.show(bar)
    }

    /// The keys came to another: only the foot says so.
    fn stand(&mut self, bar: &Bar, at: String) -> io::Result<()> {
        self.at = at;
        let foot = self.foot();
        self.sent.update(bar, Part::Full, &foot)
    }

    fn take(&mut self, bar: &Bar, place: Place, id: &str) -> io::Result<()> {
        let (browser, search) = self.entries.get(&place.instance).cloned().unwrap_or_default();
        match (self.tab, id) {
            (Tab::Apps, "calc") => self.copy(self.answer.1.clone()),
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
        launch_with(&["wl-copy"], Some(text.into_bytes()));
        self.copied = Some(now() + COPIED);
    }

    /// Out of the clipboard's history; the keys go to the one after it.
    fn remove(&mut self) {
        let found = self.found();
        let Some(clips) = self.clips.as_mut().filter(|_| self.tab == Tab::Clipboard) else { return };
        let at = found.iter().position(|item| item.id == self.at).unwrap_or_default();
        let Some(id) = found.get(at).map(|item| item.id.clone()) else { return };
        if let Some(i) = clips.iter().position(|clip| clip.id == id) {
            let clip = clips.remove(i);
            if let Some(file) = self.pictures.remove(&id) {
                // (gone already, when the card has closed)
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
        file::keep(&self.file, &self.kept);
    }

    /// Opens on a tab; on the one that's open already: closes.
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
        // (its foot says what the first one is)
        let full = if self.at.is_empty() { self.full() } else { full };
        let views = [(Part::Tab, self.tab_view()), (Part::Peek, self.peek()), (Part::Full, full)];
        for instance in self.entries.keys() {
            self.sent.show(bar, &Place::of(instance.clone()), views.clone())?;
        }
        Ok(())
    }
}

/// The id of the first that was found.
fn first(view: &View) -> Option<String> {
    let found = view.root.children().iter().find_map(|node| match &node.kind {
        Kind::Choices { items, .. } => items.first(),
        _ => None,
    });
    found.map(|item| item.id.clone())
}
