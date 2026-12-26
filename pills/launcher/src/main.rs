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
    Bar, Program, SentViews, Settings, Start, TemporaryFolder, Texts, Work, clipboard, file, load_texts, now,
    run, text_setting,
};
use ostrobar_protocol::{
    message::{ElementValue, Place, PointerButton, Surroundings, ToPill},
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
const COPIED_SIGN_MS: i64 = 1400;
/// How long the symbols stay in memory after the card has closed, in milliseconds.
const SYMBOLS_CACHED_MS: i64 = 120_000;
/// How many of the last copied characters are remembered.
const MAX_RECENT_CHARACTERS: usize = 48;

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

    fn from_name(name: &str) -> Option<Self> {
        TABS.into_iter().find(|tab| tab.name() == name)
    }

    fn has_symbols(self) -> bool {
        matches!(self, Self::Emoji | Self::Symbols | Self::Kaomoji)
    }

    fn neighbor(self, steps: usize) -> Self {
        let index = TABS.iter().position(|tab| *tab == self).unwrap_or_default();
        TABS[(index + steps) % TABS.len()]
    }
}

/// What the pill remembers about the user.
#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct History {
    /// How many times each app has been started, by the app's id.
    launches: BTreeMap<String, u32>,
    /// The copied characters, with the latest first.
    recent: Vec<String>,
}

/// The result of work that was done on another thread.
enum WorkResult {
    Apps(Vec<App>),
    /// An expression and its answer.
    Answer(String, String),
    /// The symbols, and the language of their names.
    Symbols(String, Symbols),
    /// The number of the reading, and what it found.
    Clips(u64, Vec<Clip>),
    /// The files of the pictures, by the ids of their clipboard entries. The number tells which opening of
    /// the card they were made for.
    Pictures(u64, HashMap<String, PathBuf>),
}

struct Launcher {
    surroundings: Surroundings,
    texts: Texts,
    /// Each entry's browser and search address.
    browser_settings: BTreeMap<String, (String, String)>,
    history_file: PathBuf,
    history: History,
    work: Work<WorkResult>,
    apps: Vec<App>,
    /// The list of apps is being read again.
    is_loading_apps: bool,
    /// The last expression that was worked out, and its answer.
    answer: (String, String),
    is_calculating: bool,
    symbols: Option<Symbols>,
    is_loading_symbols: bool,
    /// Reads the symbols, with their names in a language. A test has a stand-in for it.
    load_symbols: fn(&str) -> Symbols,
    /// When the symbols are dropped from memory. None if that isn't planned.
    drop_symbols_at: Option<i64>,
    clips: Option<Vec<Clip>>,
    /// Reads the clipboard history. A test has a stand-in for it.
    read_clips: fn() -> Vec<Clip>,
    /// How many times the clipboard history has been read. Only the latest reading is shown.
    clip_reading_count: u64,
    picture_files: HashMap<String, PathBuf>,
    runtime_folder: TemporaryFolder,
    opening_count: u64,
    open_card: Option<(Place, Part)>,
    tab: Tab,
    typed_text: String,
    /// The text that the pill itself has put in the field. What the user types there is kept by the bar.
    field_text: String,
    /// How many times the pill has put a text in the field. Each time makes a new field with an id of its
    /// own.
    field_number: u64,
    /// The id of the item that the user has moved to in the list. It is empty while that is still the first
    /// one.
    selected_id: String,
    first_id: Option<String>,
    /// Something was copied, and the tab shows that until this time.
    copied_until: Option<i64>,
    sent_views: SentViews,
}

fn main() -> ExitCode {
    run::<Launcher>()
}

impl Program for Launcher {
    fn start(
        bar: &Bar,
        Start { instances, surroundings, state_folder: folder, waker }: Start,
    ) -> io::Result<Self> {
        bar.send_hello(&["toggle", "tab", "search"], Vec::new())?;
        let history_file = folder.join("launcher.json");
        let mut pill = Self {
            texts: load_texts(&surroundings),
            surroundings,
            browser_settings: read_settings(&instances),
            history: file::read(&history_file),
            history_file,
            work: Work::new(waker),
            apps: Vec::new(),
            is_loading_apps: false,
            answer: Default::default(),
            is_calculating: false,
            symbols: None,
            is_loading_symbols: false,
            load_symbols: Symbols::load,
            drop_symbols_at: None,
            clips: None,
            read_clips: clips::read_history,
            clip_reading_count: 0,
            picture_files: HashMap::new(),
            runtime_folder: TemporaryFolder::new(&runtime_folder_name()),
            opening_count: 0,
            open_card: None,
            tab: Tab::Apps,
            typed_text: String::new(),
            field_text: String::new(),
            field_number: 0,
            selected_id: String::new(),
            first_id: None,
            copied_until: None,
            sent_views: SentViews::default(),
        };
        pill.load_apps();
        pill.send_views(bar)?;
        Ok(pill)
    }

    fn handle_message(&mut self, bar: &Bar, message: ToPill) -> io::Result<()> {
        match message {
            ToPill::Settings { instances } => {
                self.browser_settings = read_settings(&instances);
                self.sent_views.retain_instances(&instances);
            }
            ToPill::Surroundings { surroundings } => {
                let has_new_language = surroundings.language != self.surroundings.language;
                self.texts = load_texts(&surroundings);
                self.surroundings = surroundings;
                if has_new_language {
                    self.symbols = None;
                    self.load_tab_data();
                }
            }
            ToPill::Prepare { .. } => self.load_apps(),
            ToPill::Opened { place, part, .. } => {
                if self.open_card.is_none() {
                    self.opening_count += 1;
                    self.load_apps();
                }
                self.open_card = Some((place, part));
                self.load_tab_data();
            }
            ToPill::Closed { place, .. } => {
                if self.open_card.as_ref().is_some_and(|(open_place, _)| *open_place == place) {
                    self.reset();
                }
            }
            ToPill::Click { place, button: PointerButton::Right } => {
                return self.toggle(bar, place, Some(Tab::Emoji));
            }
            ToPill::Call { request, command, args } => {
                return self.run_command(bar, request, &command, &args);
            }
            ToPill::Action { place, action, value } => {
                let text = if let Some(ElementValue::Text(text)) = value { text } else { String::new() };
                match action.as_str() {
                    "typed" => return self.handle_typing(bar, text),
                    "take" => return self.choose_item(bar, place, &text),
                    "markMoved" => return self.select_item(bar, text),
                    // While the user only points at the pill, there is no list. Take the item that would be
                    // first in it.
                    "enter" => {
                        if let Some(first_id) = self.matching_items().first().map(|item| item.id.clone()) {
                            return self.choose_item(bar, place, &first_id);
                        }
                    }
                    _ => {
                        if let Some(tab) = action.strip_prefix("tab:").and_then(Tab::from_name) {
                            self.switch_tab(tab);
                        }
                        // The bar turns off a chip that is pressed while it is on. Send the card again to
                        // show it correctly.
                        self.sent_views.forget_part(Part::Full);
                    }
                }
            }
            ToPill::Key { action, .. } => match action.as_str() {
                "launcher.nextTab" => self.switch_tab(self.tab.neighbor(1)),
                "launcher.previousTab" => self.switch_tab(self.tab.neighbor(TABS.len() - 1)),
                "launcher.removeClip" => self.remove_selected_clip(),
                _ => {}
            },
            ToPill::ForgetUser => {
                self.history = History::default();
                self.save_history();
            }
            _ => return Ok(()),
        }
        self.send_views(bar)
    }

    fn update(&mut self, bar: &Bar) -> io::Result<()> {
        // `handle_message` already shows the changes from a message. Doing it here too would build the whole list twice
        // for each key.
        if self.handle_results() { self.send_views(bar) } else { Ok(()) }
    }

    fn next_wake(&self) -> Option<i64> {
        [self.copied_until, self.drop_symbols_at].into_iter().flatten().min()
    }
}

/// Returns the name of the folder for the pictures. Each test has its own, because the folder is emptied at the start.
fn runtime_folder_name() -> String {
    if cfg!(test) {
        format!("launcher-test-{}-{:?}", std::process::id(), std::thread::current().id())
    } else {
        "launcher".into()
    }
}

/// Removes the pill's files when it ends, so that pictures from the clipboard don't stay behind.
impl Drop for Launcher {
    fn drop(&mut self) {
        self.runtime_folder.clear();
    }
}

fn read_settings(instances: &BTreeMap<String, Settings>) -> BTreeMap<String, (String, String)> {
    let read_text = |settings, key| text_setting(settings, key).trim().to_owned();
    let read_instance = |settings| (read_text(settings, "browser"), read_text(settings, "searchAddress"));
    instances.iter().map(|(instance, settings)| (instance.clone(), read_instance(settings))).collect()
}

impl Launcher {
    /// Handles work that has finished and things whose time has come. Returns false if there is nothing new
    /// to show.
    fn handle_results(&mut self) -> bool {
        let mut has_changes = false;
        while let Some(result) = self.work.take_result() {
            has_changes = true;
            match result {
                WorkResult::Apps(apps) => (self.apps, self.is_loading_apps) = (apps, false),
                WorkResult::Answer(expression, answer) => {
                    self.answer = (expression, answer);
                    self.is_calculating = false;
                    self.start_calculation();
                }
                WorkResult::Symbols(language, symbols) => {
                    self.is_loading_symbols = false;
                    if language == self.surroundings.language {
                        self.symbols = Some(symbols);
                    } else {
                        self.load_tab_data();
                    }
                }
                WorkResult::Clips(reading, clips)
                    if reading == self.clip_reading_count
                        && self.tab == Tab::Clipboard
                        && self.open_card.is_some() =>
                {
                    self.load_pictures(clips.clone());
                    self.clips = Some(clips);
                }
                WorkResult::Pictures(opening_count, picture_files)
                    if opening_count == self.opening_count && self.open_card.is_some() =>
                {
                    self.picture_files = picture_files;
                }
                // The card was closed in the meantime, so its pictures must not stay behind.
                WorkResult::Pictures(..) if self.open_card.is_none() => self.runtime_folder.clear(),
                WorkResult::Clips(..) | WorkResult::Pictures(..) => {}
            }
        }
        has_changes |= self.copied_until.take_if(|until| *until <= now()).is_some();
        if self.drop_symbols_at.take_if(|time| *time <= now()).is_some() {
            self.symbols = None;
        }
        has_changes
    }

    fn load_apps(&mut self) {
        if !self.is_loading_apps {
            self.is_loading_apps = true;
            self.work.start(|| WorkResult::Apps(apps::installed_apps()));
        }
    }

    /// Works out what is typed, if it is maths. Only one expression is worked out at a time. If the text
    /// changes meanwhile, the new one comes next.
    fn start_calculation(&mut self) {
        let Some(expression) = maths::find_expression(&self.typed_text).filter(|_| self.tab == Tab::Apps)
        else {
            return;
        };
        if self.is_calculating || self.answer.0 == expression {
            return;
        }
        self.is_calculating = true;
        let expression = expression.to_owned();
        self.work.start(move || {
            let answer = maths::calculate(&expression);
            WorkResult::Answer(expression, answer)
        });
    }

    /// Loads what the current tab needs.
    fn load_tab_data(&mut self) {
        if self.tab.has_symbols() {
            self.drop_symbols_at = None;
            if self.symbols.is_none() && !self.is_loading_symbols {
                self.is_loading_symbols = true;
                let (language, load_symbols) = (self.surroundings.language.clone(), self.load_symbols);
                self.work.start(move || {
                    let symbols = load_symbols(&language);
                    WorkResult::Symbols(language, symbols)
                });
            }
        } else if self.tab == Tab::Clipboard && self.clips.is_none() {
            self.clip_reading_count += 1;
            let (reading, read_clips) = (self.clip_reading_count, self.read_clips);
            self.work.start(move || WorkResult::Clips(reading, read_clips()));
        }
    }

    fn is_loading(&self) -> bool {
        self.tab.has_symbols() && self.symbols.is_none() || self.tab == Tab::Clipboard && self.clips.is_none()
    }

    fn load_pictures(&self, clips: Vec<Clip>) {
        let (runtime_folder, opening_count) = (self.runtime_folder.clone(), self.opening_count);
        self.work.start(move || {
            WorkResult::Pictures(opening_count, clips::save_pictures(&clips, &runtime_folder, opening_count))
        });
    }

    /// Resets everything, so that the launcher starts from the beginning the next time. The clipboard history
    /// isn't kept.
    fn reset(&mut self) {
        self.open_card = None;
        self.tab = Tab::Apps;
        self.field_text.clear();
        self.typed_text.clear();
        self.selected_id.clear();
        self.clips = None;
        self.picture_files.clear();
        self.runtime_folder.clear();
        self.answer = Default::default();
        if self.symbols.is_some() || self.is_loading_symbols {
            self.drop_symbols_at = Some(now() + SYMBOLS_CACHED_MS);
        }
    }

    fn switch_tab(&mut self, tab: Tab) {
        if tab != self.tab {
            self.tab = tab;
            self.selected_id.clear();
            // The clipboard history is read again each time its tab opens.
            self.clips = None;
            if self.open_card.is_some() {
                self.load_tab_data();
                self.start_calculation();
            }
        }
    }

    fn handle_typing(&mut self, bar: &Bar, text: String) -> io::Result<()> {
        self.typed_text = text;
        self.selected_id.clear();
        if let Some(rest) = self.typed_text.strip_prefix(':').filter(|_| self.tab == Tab::Apps) {
            let rest = rest.to_owned();
            self.switch_tab(Tab::Emoji);
            return self.replace_field_text(bar, rest);
        }
        self.start_calculation();
        self.send_views(bar)
    }

    /// Puts another text in the field. This makes a new field, because the bar keeps what is typed in the old
    /// one.
    fn replace_field_text(&mut self, bar: &Bar, text: String) -> io::Result<()> {
        self.field_number += 1;
        (self.field_text, self.typed_text) = (text.clone(), text);
        self.start_calculation();
        self.send_views(bar)
    }

    /// The user has moved to another item in the list. Only the line at the bottom of the card changes.
    fn select_item(&mut self, bar: &Bar, id: String) -> io::Result<()> {
        self.selected_id = id;
        let footer = self.footer();
        self.sent_views.update_node(bar, Part::Full, &footer)
    }

    fn choose_item(&mut self, bar: &Bar, place: Place, id: &str) -> io::Result<()> {
        let (browser, search_address) =
            self.browser_settings.get(&place.instance).cloned().unwrap_or_default();
        match (self.tab, id) {
            (Tab::Apps, id) if is_answer_id(id) => self.copy_text(self.answer.1.clone()),
            (Tab::Apps, "url") => {
                web::full_address(&self.typed_text)
                    .iter()
                    .for_each(|address| web::open_address(address, &browser));
            }
            (Tab::Apps, "web") => web::search_web(&self.typed_text, &browser, &search_address),
            (Tab::Apps, id) => {
                let app = self.apps.iter().find(|app| id.strip_prefix("app:") == Some(app.id.as_str()));
                if let Some(app) = app {
                    app.start();
                    *self.history.launches.entry(app.id.clone()).or_default() += 1;
                    self.save_history();
                }
            }
            (Tab::Clipboard, id) => {
                if let Some(clip) = self.clips.iter().flatten().find(|clip| clip.id == id) {
                    clip.copy();
                    self.copied_until = Some(now() + COPIED_SIGN_MS);
                }
            }
            (_, symbol) => {
                self.copy_text(symbol.into());
                self.history.recent.retain(|recent| recent != symbol);
                self.history.recent.insert(0, symbol.into());
                self.history.recent.truncate(MAX_RECENT_CHARACTERS);
                self.save_history();
            }
        }
        bar.close_card(&place)?;
        self.send_views(bar)
    }

    fn copy_text(&mut self, text: String) {
        clipboard::copy_text(text);
        self.copied_until = Some(now() + COPIED_SIGN_MS);
    }

    /// Removes the selected entry from the clipboard history. The one after it is selected instead.
    fn remove_selected_clip(&mut self) {
        let items = self.matching_items();
        let Some(clips) = self.clips.as_mut().filter(|_| self.tab == Tab::Clipboard) else { return };
        let index = items.iter().position(|item| item.id == self.selected_id).unwrap_or_default();
        let Some(id) = items.get(index).map(|item| item.id.clone()) else { return };
        if let Some(clip_index) = clips.iter().position(|clip| clip.id == id) {
            let clip = clips.remove(clip_index);
            if let Some(picture_file) = self.picture_files.remove(&id) {
                // The file may already be gone if the card has been closed.
                let _ = std::fs::remove_file(picture_file);
            }
            self.selected_id = items
                .get(index + 1)
                .or(index.checked_sub(1).and_then(|previous_index| items.get(previous_index)))
                .map(|item| item.id.clone())
                .unwrap_or_default();
            std::thread::spawn(move || clip.delete());
        }
    }

    fn save_history(&self) {
        file::save(&self.history_file, &self.history);
    }

    /// Opens the launcher on a tab. If that tab is already open, the launcher is closed.
    fn toggle(&mut self, bar: &Bar, place: Place, tab: Option<Tab>) -> io::Result<()> {
        if let Some((open_place, Part::Full)) = &self.open_card
            && tab.is_none_or(|tab| tab == self.tab)
        {
            return bar.close_card(open_place);
        }
        self.switch_tab(tab.unwrap_or(self.tab));
        self.send_views(bar)?;
        bar.open_card(place, Part::Full)
    }

    fn run_command(&mut self, bar: &Bar, request: u64, command: &str, args: &[String]) -> io::Result<()> {
        let Some(instance) = self.browser_settings.keys().next() else {
            return bar.reply(request, false, "");
        };
        let place = Place::for_instance(instance.clone());
        match (command, args) {
            ("toggle", []) => self.toggle(bar, place, None)?,
            ("tab", [name]) => match Tab::from_name(name) {
                Some(tab) => self.toggle(bar, place, Some(tab))?,
                None => {
                    let tab_names = TABS.map(Tab::name).join(", ");
                    return bar.reply(request, false, format!("\"{name}\" is none of {tab_names}"));
                }
            },
            ("search", [_, ..]) => {
                self.selected_id.clear();
                self.replace_field_text(bar, args.join(" "))?;
                bar.open_card(place, Part::Full)?;
            }
            _ => return bar.reply(request, false, "toggle, mode <tab> or search <text>"),
        }
        bar.reply(request, true, "")
    }

    fn send_views(&mut self, bar: &Bar) -> io::Result<()> {
        let full_card = self.full_card();
        self.first_id = first_item_id(&full_card);
        // The line at the bottom depends on which item is first, so the card is built again now that this is
        // known.
        let full_card = if self.selected_id.is_empty() { self.full_card() } else { full_card };
        let views = [(Part::Tab, self.tab_view()), (Part::Peek, self.peek()), (Part::Full, full_card)];
        for instance in self.browser_settings.keys() {
            self.sent_views.show(bar, &Place::for_instance(instance.clone()), views.clone())?;
        }
        Ok(())
    }
}

/// Returns the id of an answer. Each answer has its own, because a screen reader is told about the first item
/// when its id changes.
fn answer_id(answer: &str) -> String {
    format!("answer:{answer}")
}

fn is_answer_id(id: &str) -> bool {
    id.starts_with("answer:")
}

/// Returns the id of the first item in the list.
fn first_item_id(view: &View) -> Option<String> {
    let first_item = view.root.children().iter().find_map(|node| match &node.kind {
        Kind::Choices { items, .. } => items.first(),
        _ => None,
    });
    first_item.map(|item| item.id.clone())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        sync::atomic::{AtomicU32, Ordering},
        thread,
        time::Duration,
    };

    fn new_pill() -> (Bar, Launcher) {
        let mut bar = Bar::stand_in();
        let start = Start::for_test(&mut bar, "launcher", serde_json::json!({})).unwrap();
        let mut pill = Launcher::start(&bar, start).unwrap();
        pill.load_symbols = |language| {
            thread::sleep(Duration::from_millis(50));
            Symbols::with_name(language)
        };
        pill.read_clips = Vec::new;
        (bar, pill)
    }

    fn open_tab(bar: &Bar, pill: &mut Launcher, tab: Tab) {
        let place = Place::for_instance("launcher");
        let opened = ToPill::Opened { place: place.clone(), part: Part::Full, rows: 0 };
        pill.handle_message(bar, opened).unwrap();
        let action = format!("tab:{}", tab.name());
        pill.handle_message(bar, ToPill::Action { place, action, value: None }).unwrap();
    }

    fn change_language(bar: &Bar, pill: &mut Launcher, language: &str) {
        let surroundings = Surroundings { language: language.into(), ..Surroundings::default() };
        pill.handle_message(bar, ToPill::Surroundings { surroundings }).unwrap();
    }

    /// Updates the pill until this is so. Returns false if it takes too long.
    fn wait_for(bar: &Bar, pill: &mut Launcher, is_so: impl Fn(&Launcher) -> bool) -> bool {
        for _ in 0..200 {
            pill.update(bar).unwrap();
            if is_so(pill) {
                return true;
            }
            thread::sleep(Duration::from_millis(5));
        }
        false
    }

    #[test]
    fn the_symbols_follow_the_language() {
        let (bar, mut pill) = new_pill();
        change_language(&bar, &mut pill, "en");
        open_tab(&bar, &mut pill, Tab::Emoji);
        change_language(&bar, &mut pill, "sv");
        let has_names_in = |pill: &Launcher, language: &str| {
            pill.symbols.as_ref().is_some_and(|symbols| symbols.first_name() == Some(language))
        };
        assert!(wait_for(&bar, &mut pill, |pill| !pill.is_loading_symbols && has_names_in(pill, "sv")));
        change_language(&bar, &mut pill, "de");
        assert!(wait_for(&bar, &mut pill, |pill| has_names_in(pill, "de")), "the tab is still open");
    }

    #[test]
    fn an_old_clipboard_history_doesnt_replace_a_newer_one() {
        static READING_COUNT: AtomicU32 = AtomicU32::new(0);
        let (bar, mut pill) = new_pill();
        pill.read_clips = || {
            let is_first = READING_COUNT.fetch_add(1, Ordering::SeqCst) == 0;
            thread::sleep(Duration::from_millis(if is_first { 200 } else { 0 }));
            vec![Clip::with_text(if is_first { "old" } else { "new" })]
        };
        open_tab(&bar, &mut pill, Tab::Clipboard);
        assert!(wait_for(&bar, &mut pill, |_| READING_COUNT.load(Ordering::SeqCst) == 1));
        pill.handle_message(&bar, ToPill::Closed { place: Place::for_instance("launcher"), by_tab: false })
            .unwrap();
        open_tab(&bar, &mut pill, Tab::Clipboard);
        assert!(wait_for(&bar, &mut pill, |pill| pill.clips.is_some()));
        thread::sleep(Duration::from_millis(300));
        pill.update(&bar).unwrap();
        assert_eq!(pill.clips, Some(vec![Clip::with_text("new")]));
    }
}
