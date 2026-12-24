//! The settings pill (⚙), with the bar's settings. The peek has the quick ones, which are the themes, and the
//! full card has all of them. It is a pill like any other: it reads and changes the bar's settings through
//! `manage` in the protocol.

mod aids;
mod apps;
mod automations;
mod dates;
mod desktop;
mod editor;
mod installs;
mod keys;
mod lens;
mod maker;
mod own;
mod pages;
mod parts;
mod privacy;
mod share;

use dates::Dates;
use editor::Editor;
use installs::Installs;
use ostrobar_pill::parts::scroll;
use ostrobar_pill::{
    Bar, Clock, Hello, Program, Start, Waker, Words, is_installed, launch_with, notice, run, words,
};
use ostrobar_protocol::{
    look::{Align, CardWidth, TextSize},
    message::{FromPill, Parcel, Place, Surroundings, ToPill, Value},
    node::{Kind, Node},
    view::{Part, Style, View},
};
use pages::Page;
use parts::{button, chip, column, line, line_aligned};
use privacy::Privacy;
use serde::Deserialize;
use serde_json::{Map, Value as Json, json};
use std::{
    collections::BTreeMap,
    io,
    process::{Command, ExitCode},
    sync::{Arc, Mutex},
    thread,
    time::Duration,
};

/// The time after which a card that is closed has faded away.
const FADES: Duration = Duration::from_millis(500);
const PICKER: &str = "hyprpicker";

/// What the bar has told the pill about itself, from the latest answer.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct Got {
    settings: Map<String, Json>,
    theme: Now,
    themes: Vec<Theme>,
    language: String,
    languages: Vec<Tongue>,
    sizes: Vec<Size>,
    pills: Vec<own::Pill>,
    others: Vec<own::Other>,
    /// The bars that a pill can be added to.
    bars: Vec<own::Bar>,
    places: privacy::Places,
    automations: Automations,
    wallpaper: desktop::Wallpaper,
    keys: keys::Keys,
    /// None if the plugin for it isn't loaded.
    lens: Option<lens::Lens>,
}

#[derive(Debug, Default, Deserialize)]
struct Automations {
    some: bool,
    on: bool,
    now: String,
}

#[derive(Debug, Default, Deserialize)]
struct Now {
    name: String,
    light: bool,
    made: Option<editor::Made>,
}

#[derive(Debug, Deserialize)]
pub struct Theme {
    name: String,
    scheme: String,
    title: String,
    variant: String,
    light: bool,
    order: f64,
    colors: BTreeMap<String, String>,
}

#[derive(Debug, Deserialize)]
struct Tongue {
    code: String,
    name: String,
}

#[derive(Debug, Deserialize)]
pub struct Size {
    key: String,
    least: f64,
    most: f64,
    value: f64,
    own: bool,
}

const WHAT: [&str; 12] = [
    "settings",
    "theme",
    "themes",
    "language",
    "languages",
    "sizes",
    "pills",
    "places",
    "automations",
    "wallpaper",
    "keys",
    "lens",
];
/// The bar has to read these from every pill's files, so they are only asked for while the page with the
/// pills is shown.
const FOR_PILLS: [&str; 2] = ["others", "bars"];

impl Got {
    fn is_on(&self, key: &str) -> bool {
        self.settings.get(key) == Some(&Json::Bool(true))
    }

    /// Whether `key` is true inside one of the config's objects.
    fn has(&self, object: &str, key: &str) -> bool {
        self.settings.get(object).and_then(|o| o.get(key)) == Some(&Json::Bool(true))
    }

    fn setting(&self, key: &str) -> String {
        self.settings.get(key).and_then(Json::as_str).unwrap_or_default().into()
    }

    fn text(&self, object: &str, key: &str) -> String {
        self.settings.get(object).and_then(|o| o.get(key)).and_then(Json::as_str).unwrap_or_default().into()
    }

    fn automation_list(&self) -> &[Json] {
        self.settings.get("automations").and_then(Json::as_array).map(Vec::as_slice).unwrap_or_default()
    }

    /// Returns the names of the bar's modes.
    fn modes(&self) -> Vec<String> {
        let modes = self.settings.get("modes").and_then(Json::as_object);
        modes.into_iter().flatten().map(|(name, _)| name.clone()).collect()
    }
}

/// The font families that the user can choose.
#[derive(Debug, Default)]
pub struct Fonts {
    /// The fonts that also contain the bar's icons, which are some of the characters in a Nerd Font.
    bar: Vec<String>,
    all: Vec<String>,
    monospace: Vec<String>,
}

struct Settings {
    words: Words,
    got: Got,
    page: Page,
    /// The pill whose settings are shown: its instance, or the name of the pill if there can be several of
    /// it.
    chosen: Option<String>,
    adding: Option<own::Adding>,
    /// The instance that the user has been asked about removing, and the setting that tells it apart.
    removing: Option<(String, Json)>,
    /// Whether the last change failed.
    failed: bool,
    wrong: own::Wrong,
    dates: Dates,
    privacy: Privacy,
    /// The request about the user's places that is waiting for an answer, and the key of the text to show if
    /// it fails.
    waited: Option<(u64, &'static str)>,
    clock: Clock,
    automations: automations::Draft,
    /// The theme editor, while its page is shown.
    editor: Option<Editor>,
    /// The request to save the edited theme, and whether the theme has a name.
    keeping: Option<(u64, bool)>,
    /// The theme was saved under a name. A screen reader says so when the page has been shown again, because
    /// it stops talking when the keyboard focus moves.
    is_kept: bool,
    /// The action that was last given a key, such as "bar/bar.left".
    new_key: Option<String>,
    picking: Option<Picking>,
    waker: Waker,
    /// The id of the node that gets the keyboard focus next time the card is shown, if the node that had it
    /// is gone.
    back_to: Option<String>,
    /// The installed fonts, once they have been looked for.
    fonts: Option<Fonts>,
    cursors: Option<Vec<String>>,
    /// The apps that can follow the theme, once the bar has answered. `apps_asked` is the request, and
    /// `copied` further down is the app whose line was copied.
    apps: Vec<apps::App>,
    apps_asked: u64,
    /// What the set-up has set up, asked for in the same way as the apps.
    installs: Installs,
    installs_asked: u64,
    copied: Option<String>,
    /// The name under which the pill is a receiver of pictures. None while the wallpaper doesn't follow the
    /// theme.
    offered: Option<String>,
    ledger: share::Ledger,
    /// The accessibility aids that have a switch.
    switches: aids::Switches,
    /// The pictures that are being written to the config, by the request that writes them.
    receiving: BTreeMap<u64, Receiving>,
    request: u64,
    /// The latest request for the bar's state. The answer to an older one is ignored.
    asked: u64,
}

/// A colour that the user is picking from the screen, while the card is closed.
struct Picking {
    name: String,
    /// The colour, once the picker program has ended. It is empty if the user didn't pick one.
    color: Arc<Mutex<Option<String>>>,
}

struct Receiving {
    /// The request from the sender, which the receipt answers.
    request: u64,
    id: String,
    shared: share::Shared,
    info: String,
}

fn main() -> ExitCode {
    run::<Settings>()
}

impl Program for Settings {
    fn start(bar: &Bar, Start { surroundings, folder, waker, .. }: Start) -> io::Result<Self> {
        let mut pill = Self {
            words: words(&surroundings),
            got: Got::default(),
            page: Page::Theme,
            chosen: None,
            adding: None,
            removing: None,
            failed: false,
            wrong: None,
            dates: Dates::default(),
            privacy: Privacy::default(),
            waited: None,
            clock: Clock::new(&surroundings, &Map::new()),
            automations: automations::Draft::default(),
            editor: None,
            keeping: None,
            is_kept: false,
            new_key: None,
            picking: None,
            waker,
            back_to: None,
            fonts: None,
            cursors: None,
            apps: Vec::new(),
            apps_asked: 0,
            installs: Installs::default(),
            installs_asked: 0,
            copied: None,
            offered: None,
            ledger: share::Ledger::read(folder.join("wallpaper-share.json")),
            switches: aids::Switches::read(folder.join("aids.json")),
            receiving: BTreeMap::new(),
            request: 0,
            asked: 0,
        };
        pill.dates.set(&surroundings);
        pill.hello(bar)?;
        pill.show_tab(bar)?;
        pill.ask(bar)?;
        Ok(pill)
    }

    fn hear(&mut self, bar: &Bar, message: ToPill) -> io::Result<()> {
        match message {
            ToPill::Surroundings { surroundings } => {
                self.surrounded(&surroundings);
                self.show_tab(bar)?;
            }
            // The bar doesn't say when a pill gets or loses its card, so everything is asked for again when
            // the card opens.
            ToPill::Changed | ToPill::Opened { part: Part::Full, .. } => {
                self.ask(bar)?;
                self.ask_installed(bar)?;
            }
            // The card is only closed while the user picks a colour, so nothing is reset.
            ToPill::Closed { .. } if self.picking.is_some() => {}
            ToPill::Closed { .. } => {
                self.leave_editor(bar)?;
                self.dates.forget();
                self.privacy = Privacy::default();
                self.automations = automations::Draft::default();
                (self.is_kept, self.new_key) = (false, None);
                // More of them may be installed before the card is opened next time.
                (self.fonts, self.cursors, self.copied) = (None, None, None);
            }
            ToPill::Managed { request, result } if self.waited.is_some_and(|(asked, _)| asked == request) => {
                self.placed(bar, result.is_ok())?;
            }
            ToPill::Managed { request, result } if self.receiving.contains_key(&request) => {
                self.received(bar, request, result.map(drop))?;
            }
            ToPill::Managed { request, result }
                if self.keeping.is_some_and(|(asked, _)| asked == request) =>
            {
                self.kept(bar, result)?;
            }
            ToPill::Managed { request, result } => match result {
                Ok(got) if request == self.asked => {
                    self.got = serde_json::from_value(got).unwrap_or_default();
                    // Another pill may have got the same instance name since, so the id has to match too.
                    let pills = &self.got.pills;
                    self.removing.take_if(|(instance, id)| {
                        !pills.iter().any(|pill| pill.instance == *instance && pill.id() == *id)
                    });
                    if self.editor.as_ref().is_some_and(|editor| editor.is_old(&self.got)) {
                        self.editor = None;
                    }
                    self.offer(bar)?;
                    self.show(bar)?;
                    if std::mem::take(&mut self.is_kept) {
                        self.say(bar, self.words.t("the_theme_is_saved", &[]))?;
                    }
                }
                Ok(apps) if request == self.apps_asked => {
                    self.apps = serde_json::from_value(apps).unwrap_or_default();
                    self.show(bar)?;
                }
                Ok(its) if request == self.installs_asked => {
                    self.installs = serde_json::from_value(its).unwrap_or_default();
                    self.show(bar)?;
                }
                Ok(_) => {}
                Err(why) => {
                    eprintln!("the bar didn't: {why}");
                    if [self.asked, self.apps_asked, self.installs_asked].contains(&request) {
                        return Ok(());
                    }
                    if self.page == Page::Pills {
                        self.failed = true;
                        self.show(bar)?;
                    }
                    // Only that page shows it, and there it may be out of sight.
                    self.say(bar, self.words.t("it_wasn_t_saved", &[]))?;
                }
            },
            ToPill::ShowSettings { pill, instance } => {
                let is_one_of_several =
                    self.got.pills.iter().any(|one| one.pill == pill && one.several.is_some());
                self.chosen = Some(if is_one_of_several { pill } else { instance });
                self.turn(bar, Page::Pills)?;
                self.show(bar)?;
                bar.open(place(), Part::Full)?;
            }
            ToPill::Action { action, value, .. } => self.act(bar, &action, value)?,
            ToPill::Parcel { request, receiver, id, parcel, .. } if receiver == share::RECEIVER => {
                self.receive(bar, request, id, &parcel)?;
            }
            ToPill::ParcelState { request, id, .. } => {
                let state = self.ledger.state(&id, &self.got);
                bar.send(&FromPill::ParcelState { request, state })?;
            }
            ToPill::Withdraw { id, .. } => {
                if let Some(pictures) = self.ledger.take_back(&id, &self.got) {
                    self.set_pictures(bar, pictures)?;
                }
            }
            ToPill::Call { request, command, args } => self.told(bar, request, &command, &args)?,
            _ => {}
        }
        Ok(())
    }

    fn follow(&mut self, bar: &Bar) -> io::Result<()> {
        self.picked(bar)
    }
}

impl Settings {
    fn surrounded(&mut self, surroundings: &Surroundings) {
        self.words = words(surroundings);
        self.clock = Clock::new(surroundings, &Map::new());
        self.dates.set(surroundings);
    }

    /// Has a screen reader say something that the card doesn't show where the keyboard is.
    fn say(&self, bar: &Bar, text: String) -> io::Result<()> {
        bar.send(&FromPill::Announce { place: place(), text })
    }

    fn hello(&self, bar: &Bar) -> io::Result<()> {
        bar.hello_with(Hello {
            commands: &["open", "close", "section"],
            manages: true,
            receivers: self.offered.clone().map(share::receiver).into_iter().collect(),
            ..Hello::default()
        })
    }

    /// Offers to receive pictures, but only while the wallpaper follows the theme.
    fn offer(&mut self, bar: &Bar) -> io::Result<()> {
        let offers = self.got.follows("wallpaper").then(|| self.words.t("wallpaper", &[]));
        if offers == self.offered {
            return Ok(());
        }
        self.offered = offers;
        self.hello(bar)
    }

    /// Writes a picture that another pill has sent into the config. The sender gets its receipt when that is
    /// done, in [`Self::received`].
    fn receive(&mut self, bar: &Bar, request: u64, id: String, parcel: &Parcel) -> io::Result<()> {
        let not = |why: &str| bar.send(&FromPill::Receipt { request, info: None, why: why.into() });
        let path = match share::Sent::read(&parcel.data) {
            share::Sent::One(path) if !self.got.theme.name.is_empty() => path,
            share::Sent::Many => {
                let why = self.words.t("wallpaper_one_picture", &[]);
                notice::tell("image-x-generic", false, &self.words.t("wallpaper", &[]), &why);
                return not(&why);
            }
            _ => return not("no picture there"),
        };
        let shared = self.ledger.new_one(&id, path, &self.got);
        let worn = self.got.themes.iter().find(|theme| theme.name == self.got.theme.name);
        let theme = worn.map_or_else(String::new, |theme| format!("{} {}", theme.title, theme.variant));
        let info = self.words.t("wallpaper_for", &[("theme", theme.into())]);
        let asked = self.set_pictures(bar, shared.pictures(&self.got))?;
        self.receiving.insert(asked, Receiving { request, id, shared, info });
        Ok(())
    }

    fn received(&mut self, bar: &Bar, asked: u64, done: Result<(), String>) -> io::Result<()> {
        let Some(Receiving { request, id, shared, info }) = self.receiving.remove(&asked) else {
            return Ok(());
        };
        let (info, why) = match done {
            Ok(()) => {
                self.ledger.put(id, shared, &self.got);
                (Some(info), String::new())
            }
            Err(why) => (None, why),
        };
        bar.send(&FromPill::Receipt { request, info, why })?;
        // Whether it worked or not, this gets the wallpaper as it is now.
        self.ask(bar)
    }

    fn set_pictures(&mut self, bar: &Bar, pictures: Json) -> io::Result<u64> {
        let change = json!({ "key": "wallpaper", "member": "pictures", "value": pictures });
        let asked = self.manage(bar, "set", change)?;
        // This is changed here at once, so that another change made before the bar answers starts from it.
        let wallpaper = self.got.settings.entry("wallpaper").or_insert_with(|| json!({}));
        if let Some(wallpaper) = wallpaper.as_object_mut() {
            wallpaper.insert("pictures".into(), pictures);
        }
        Ok(asked)
    }

    /// Asks for the apps or for what is set up, while a page that shows them is open. An app may have been
    /// installed or its config changed.
    fn ask_installed(&mut self, bar: &Bar) -> io::Result<()> {
        if self.page == Page::Apps {
            self.apps_asked = self.manage(bar, "apps", Json::Null)?;
        }
        // The page with the pills only needs the command that starts the set-up.
        let is_told = self.page == Page::Pills && self.installs.is_told();
        if matches!(self.page, Page::Access | Page::Captures | Page::Pills) && !is_told {
            self.installs_asked = self.manage(bar, "setUp", Json::Null)?;
        }
        Ok(())
    }

    /// Carries out an action in one of the automations. The whole list is written to the config, with one
    /// automation per line.
    fn automate(&mut self, bar: &Bar, action: &str, value: Option<Value>) -> io::Result<()> {
        let mut all = self.got.automation_list().to_vec();
        match automations::act(&mut all, action, &as_json(value), &mut self.automations, &self.got) {
            Some(automations::Done::Changed) => {}
            Some(automations::Done::Shown) => return self.show(bar),
            None => return Ok(()),
        }
        let added = (action == "add").then(|| [("index", all.len().into())]);
        let list = if all.is_empty() { Json::Null } else { Json::Array(all) };
        if list.is_null() {
            // Without automations there is nothing to follow, so the setting for that is removed as well.
            self.manage(bar, "set", json!({ "key": "automationsOn", "value": null }))?;
        }
        self.manage(bar, "set", json!({ "key": "automations", "value": list }))?;
        // This is changed here at once, so that another change made before the bar answers starts from it.
        self.got.settings.insert("automations".into(), list);
        self.show(bar)?;
        added.map_or(Ok(()), |index| self.say(bar, self.words.t("automation_is_added", &index)))
    }

    /// Switches to another page.
    fn turn(&mut self, bar: &Bar, page: Page) -> io::Result<()> {
        if page != self.page {
            self.leave_editor(bar)?;
            self.new_key = None;
        }
        if page == Page::Pills && self.page != page {
            self.page = page;
            self.ask(bar)?;
        }
        self.page = page;
        self.ask_installed(bar)
    }

    /// Carries out an action in the theme editor. The bar shows the result at once.
    fn edit(&mut self, bar: &Bar, action: &str, value: Option<&Value>) -> io::Result<()> {
        let Some(editor) = &mut self.editor else { return Ok(()) };
        let before = editor.preview();
        match editor.act(action, value) {
            None => return Ok(()),
            Some(editor::Done::Shown) => {}
            Some(editor::Done::At(id)) => self.back_to = Some(id),
            Some(editor::Done::Pick(name)) => return self.pick(bar, name),
            Some(editor::Done::Keep { named }) => return self.keep(bar, named),
            Some(editor::Done::Cancel(theme)) => {
                self.editor = None;
                self.manage(bar, "preview", Json::Null)?;
                if let Some(theme) = theme {
                    self.manage(bar, "set", json!({ "key": "theme", "value": theme }))?;
                }
                return self.show(bar);
            }
        }
        let preview = editor.preview();
        if preview != before {
            self.manage(bar, "preview", preview)?;
        }
        self.show(bar)
    }

    fn keep(&mut self, bar: &Bar, named: bool) -> io::Result<()> {
        let Some(editor) = self.editor.as_mut().filter(|editor| editor.changed) else { return Ok(()) };
        let theme = editor.theme(named);
        // A name may be refused, and then the theme still has to be saved.
        editor.changed = named;
        self.keeping = Some((self.manage(bar, "saveTheme", theme)?, named));
        Ok(())
    }

    fn kept(&mut self, bar: &Bar, result: Result<Json, String>) -> io::Result<()> {
        let named = self.keeping.take().is_some_and(|(_, named)| named);
        let Some(editor) = &mut self.editor else {
            result.err().iter().for_each(|why| eprintln!("the theme isn't kept: {why}"));
            return Ok(());
        };
        let done = result.is_ok();
        match result {
            // The editor starts again from the saved theme, when the bar tells about it.
            Ok(_) if named => (self.editor, self.is_kept) = (None, true),
            Ok(theme) => editor.is_kept(theme.get("theme").and_then(Json::as_str).unwrap_or_default()),
            Err(why) => (editor.why, editor.changed) = (why, true),
        }
        // If the theme was saved under a name, the page is shown again when [`ToPill::Changed`] comes.
        if self.editor.is_none() {
            return Ok(());
        }
        self.show(bar)?;
        if done { self.say(bar, self.words.t("the_theme_is_saved", &[])) } else { Ok(()) }
    }

    /// Saves the edited theme, but not a colour that is still in the picker.
    fn leave_editor(&mut self, bar: &Bar) -> io::Result<()> {
        self.keep(bar, false)?;
        if self.editor.take().is_some_and(|editor| editor.is_worn()) {
            self.manage(bar, "preview", Json::Null)?;
        }
        Ok(())
    }

    /// Picks a colour from the screen. The card is closed first, so that the user can also pick from what is
    /// under it.
    fn pick(&mut self, bar: &Bar, name: String) -> io::Result<()> {
        if self.picking.is_some() {
            return Ok(());
        }
        let color = Arc::new(Mutex::new(None));
        let (there, waker) = (color.clone(), self.waker.clone());
        thread::spawn(move || {
            thread::sleep(FADES);
            let out = Command::new(PICKER).args(["-f", "hex"]).output();
            let out =
                out.map(|out| String::from_utf8_lossy(&out.stdout).trim().to_owned()).unwrap_or_else(|e| {
                    eprintln!("{PICKER} can't be started: {e}");
                    String::new()
                });
            if let Ok(mut there) = there.lock() {
                *there = Some(out);
            }
            waker.wake();
        });
        self.picking = Some(Picking { name, color });
        bar.close_for_window(&place())
    }

    fn picked(&mut self, bar: &Bar) -> io::Result<()> {
        let Some(color) = self.picking.as_ref().and_then(|picking| picking.color.lock().ok()?.take()) else {
            return Ok(());
        };
        let (Some(Picking { name, .. }), Some(editor)) = (self.picking.take(), &mut self.editor) else {
            return Ok(());
        };
        editor.got_color(&name, &color);
        let preview = editor.preview();
        self.manage(bar, "preview", preview)?;
        self.back_to = Some(format!("editor:screen:{name}"));
        self.show(bar)?;
        bar.open(place(), Part::Full)
    }

    fn manage(&mut self, bar: &Bar, command: &str, data: Json) -> io::Result<u64> {
        self.request += 1;
        bar.send(&FromPill::Manage { request: self.request, command: command.into(), data })?;
        Ok(self.request)
    }

    fn ask(&mut self, bar: &Bar) -> io::Result<()> {
        let more = if self.page == Page::Pills { &FOR_PILLS[..] } else { &[] };
        self.asked = self.manage(bar, "get", json!([&WHAT, more].concat()))?;
        Ok(())
    }

    /// Changes one of a pill's own settings to what the user chose or typed.
    fn set_own(&mut self, bar: &Bar, action: &str, name: &str, said: &Json) -> io::Result<()> {
        let Some((pill, key)) = own::find(&self.got.pills, name) else { return Ok(()) };
        let value = pill.read(key, said);
        let value =
            value.filter(|value| pill.may_be(key, value.as_str().unwrap_or_default(), &self.got.pills));
        let change = value.map(|value| own::change(pill, key, value));
        let wrong = change.is_none().then(|| action.to_owned());
        if wrong != self.wrong {
            self.wrong = wrong;
            self.show(bar)?;
        }
        match change {
            Some(change) => self.manage(bar, "setPill", change).map(drop),
            None => Ok(()),
        }
    }

    /// Moves one of a pill's entries from one row to another. If `row` is None, the entry is removed from the
    /// config.
    fn place_pill(
        &mut self,
        bar: &Bar,
        instance: &str,
        from: Option<&str>,
        row: Option<&str>,
    ) -> io::Result<()> {
        let Some(its) = self.got.pills.iter().find(|pill| pill.instance == instance) else { return Ok(()) };
        let change =
            json!({ "pill": its.pill, "instance": instance, "own": its.id(), "from": from, "row": row });
        self.manage(bar, "placePill", change).map(drop)
    }

    /// Sends a request about the user's places. The answer may take a while, because the user may have to
    /// unlock the keyring. `otherwise` is the key of the text to show if it fails.
    fn place(&mut self, bar: &Bar, command: &str, data: Json, otherwise: &'static str) -> io::Result<()> {
        self.privacy = Privacy::default();
        self.waited = Some((self.manage(bar, command, data)?, otherwise));
        self.show(bar)
    }

    /// Shows the result of a request about the places.
    fn placed(&mut self, bar: &Bar, done: bool) -> io::Result<()> {
        let Some((_, otherwise)) = self.waited.take() else { return Ok(()) };
        let forgotten = otherwise == privacy::NOT_PLACES;
        self.privacy.said = if done { forgotten.then_some(privacy::FORGOTTEN) } else { Some(otherwise) };
        self.show(bar)?;
        self.ask(bar)
    }

    fn act(&mut self, bar: &Bar, action: &str, value: Option<Value>) -> io::Result<()> {
        self.failed = false;
        if let Some(name) = action.strip_prefix("own:") {
            let said = match value {
                Some(Value::Bool(on)) => json!(on),
                Some(Value::Text(text)) => json!(text),
                _ => return Ok(()),
            };
            return self.set_own(bar, action, name, &said);
        }
        if let Some(action) = action.strip_prefix("auto:") {
            return self.automate(bar, action, value);
        }
        if let Some(action) = action.strip_prefix("editor:") {
            return self.edit(bar, action, value.as_ref());
        }
        if let Some(aid) = action.strip_prefix("aid:").and_then(aids::Aid::named) {
            let change = self.switches.turn(aid, value == Some(Value::Bool(true)), &self.got);
            return self.manage(bar, "set", change).map(drop);
        }
        if let Some(name) = action.strip_prefix("default:") {
            let Some((pill, key)) = own::find(&self.got.pills, name) else { return Ok(()) };
            let change = own::change(pill, key, Json::Null);
            return self.manage(bar, "setPill", change).map(drop);
        }
        if self.act_by_its_whole_name(bar, action, value.as_ref())? {
            return Ok(());
        }
        // A key is used exactly as it is written, so this comes before texts such as "true" are converted
        // below.
        if let Some((what @ ("key" | "unkey"), name)) = action.split_once(':') {
            self.new_key = (what == "key").then(|| name.to_owned());
            let change = match &value {
                Some(Value::Text(key)) if what == "key" => self.got.keys.with(name, key),
                _ => self.got.keys.without(name),
            };
            return change.map_or(Ok(()), |change| self.manage(bar, "setKeys", change).map(drop));
        }
        // The value of a choice is always a text, also for on and off.
        let value = match as_json(value) {
            Json::String(text) => text.parse::<bool>().map_or_else(|_| json!(text), |on| json!(on)),
            value => value,
        };
        let (what, name) = action.split_once(':').unwrap_or((action, ""));
        self.act_by_sort(bar, what, name, value)
    }

    /// Carries out the actions that are identified by their whole name. Returns false if the action is one
    /// for `act_by_sort`.
    fn act_by_its_whole_name(&mut self, bar: &Bar, action: &str, value: Option<&Value>) -> io::Result<bool> {
        match (action, value) {
            ("typing", Some(Value::Text(text))) => {
                self.dates.typed = Some(text.clone());
                self.show(bar)?;
            }
            ("pattern", Some(Value::Text(text))) => {
                let Some(pattern) = dates::pattern(text) else { return Ok(true) };
                let change = json!({ "key": "dateTime", "member": "date", "value": pattern });
                self.manage(bar, "set", change)?;
            }
            ("set:dateTime.date", Some(Value::Text(chosen))) => {
                self.dates.forget();
                self.dates.own = chosen == dates::OWN;
                if !self.dates.own {
                    // The other formats are saved like any other setting.
                    return Ok(false);
                }
                self.show(bar)?;
            }
            ("atHome", Some(Value::Text(on))) => {
                self.place(bar, "place", json!({ "atHome": on == "true" }), privacy::LOCKED)?;
            }
            ("intoKeyring", _) => self.place(bar, "place", json!(action), privacy::LOCKED)?,
            ("forget", _) => self.place(bar, "forget", Json::Null, privacy::NOT_PLACES)?,
            ("lens:on", Some(Value::Bool(on))) => {
                self.manage(bar, "lens", json!(if *on { "on" } else { "off" }))?;
            }
            ("askForget" | "keepIt", _) => {
                self.privacy = Privacy { asking: action == "askForget", said: None };
                self.show(bar)?;
            }
            ("set:automationsOn", Some(Value::Bool(true))) => {
                let change = json!({ "key": "automationsOn", "value": null });
                self.manage(bar, "set", change)?;
            }
            // On is the default for these, so the setting is removed from the config.
            ("set:dateTime.weekNumbers" | "set:nightLightExceptions.fullscreen", Some(Value::Bool(true))) => {
                let (key, member) = action.trim_start_matches("set:").split_once('.').unwrap_or_default();
                let change = json!({ "key": key, "member": member, "value": null });
                self.manage(bar, "set", change)?;
            }
            ("pausedBy", Some(Value::Text(typed))) => {
                let apps: Vec<_> = typed.split(',').map(str::trim).filter(|app| !app.is_empty()).collect();
                let apps = if apps.is_empty() { Json::Null } else { json!(apps) };
                let change = json!({ "key": "nightLightExceptions", "member": "apps", "value": apps });
                self.manage(bar, "set", change)?;
            }
            ("picture" | "restore:picture", _) => {
                let path = match value {
                    Some(Value::Text(path)) => path.as_str(),
                    _ => "",
                };
                let pictures = self.got.pictures_with(path);
                self.set_pictures(bar, pictures)?;
            }
            ("restore:pointer", _) => {
                for key in ["cursorTheme", "cursorColor", "cursorOutline"] {
                    self.manage(bar, "set", json!({ "key": key, "value": null }))?;
                }
            }
            _ => return Ok(false),
        }
        Ok(true)
    }

    /// Carries out the actions that say after a colon what they are about, such as `page:look` or
    /// `set:barEdge`.
    fn act_by_sort(&mut self, bar: &Bar, what: &str, name: &str, value: Json) -> io::Result<()> {
        let change = match what {
            "page" => {
                self.turn(bar, Page::named(name).unwrap_or(self.page))?;
                return self.show(bar);
            }
            "copy" => {
                let Some(line) = apps::line_of(&self.apps, name) else { return Ok(()) };
                launch_with(&["wl-copy"], Some(line.as_bytes().to_vec()));
                self.copied = Some(name.into());
                return self.show(bar);
            }
            "copyLine" => {
                let Some(line) = self.got.keys.line() else { return Ok(()) };
                launch_with(&["wl-copy"], Some(line.as_bytes().to_vec()));
                self.copied = Some(keys::LINE.into());
                return self.show(bar);
            }
            "setUp" => {
                // The name is a step of the set-up, sometimes followed by a pill and the row for it.
                let mut step = name.splitn(3, '/');
                let first = format!("--{}", step.next().unwrap_or_default());
                let step: Vec<_> = std::iter::once(first.as_str()).chain(step).collect();
                let title = self.words.t(self.page.title(), &[]);
                if self.installs.start(&step, &title, &self.words) {
                    self.adding = None;
                    // The card is closed so that the terminal gets the keyboard focus.
                    return bar.close_for_window(&place());
                }
                return Ok(());
            }
            // Esc on a page sends this, and the keyboard focus goes back to the chip of that page.
            "sections" => return bar.open(place(), Part::Full),
            "pill" => {
                self.chosen = if self.chosen.as_deref() == Some(name) { None } else { Some(name.into()) };
                self.wrong = None;
                return self.show(bar);
            }
            // If the pill is moved to nowhere from its only place, the user is asked first.
            "place" => {
                let Some((instance, from)) = name.split_once(':') else { return Ok(()) };
                let row = value.as_str().filter(|row| !row.is_empty());
                if row == Some(from) {
                    return Ok(());
                }
                let its = self.got.pills.iter().find(|pill| pill.instance == instance);
                if row.is_none() && its.is_none_or(|pill| pill.places.len() < 2) {
                    self.removing = its.map(|pill| (instance.to_owned(), pill.id()));
                    return self.show(bar);
                }
                self.removing = None;
                self.show(bar)?;
                return self.place_pill(bar, instance, Some(from), row);
            }
            // An empty name means that the pill stays.
            "removing" => {
                let its = self.got.pills.iter().find(|pill| pill.instance == name);
                self.removing = its.map(|pill| (name.to_owned(), pill.id()));
                return self.show(bar);
            }
            "unplace" => {
                let was = self.removing.take().filter(|(instance, _)| instance == name);
                return was.map_or(Ok(()), |_| self.place_pill(bar, name, None, None));
            }
            "placeNew" => {
                self.adding = None;
                let new = name.split_once('/').and_then(|(pill, row)| own::new(&self.got.pills, pill, row));
                self.show(bar)?;
                return new.map_or(Ok(()), |new| self.manage(bar, "placePill", new).map(drop));
            }
            "add" => {
                let one = own::Adding { pill: name.into(), bar: None };
                self.adding = Some(one).filter(|one| !one.pill.is_empty());
                return self.show(bar);
            }
            "addTo" => {
                self.adding.iter_mut().for_each(|adding| adding.bar = Some(name.into()));
                return self.show(bar);
            }
            // The button that adds a pill for its services sends no value, and that means on.
            "service" => {
                let change = json!({ "pill": name, "on": value != false });
                return self.manage(bar, "setService", change).map(drop);
            }
            "extra" => {
                json!({ "key": "extras", "member": name, "value": if value == true { value } else { Json::Null } })
            }
            "open" => return bar.open(place(), Part::Full),
            "config" | "privacy" => {
                self.manage(bar, "open", json!(what))?;
                return bar.close_for_window(&place());
            }
            "theme" => json!({ "key": "theme", "value": name }),
            "size" => json!({ "key": "look", "member": name, "value": value }),
            "reset" => json!({ "key": "look", "member": name, "value": null }),
            "set" => match name.split_once('.') {
                // An empty value means that the user has no setting of their own, so that the theme's or the
                // default is used.
                Some((key, member)) if value == "" => json!({ "key": key, "member": member, "value": null }),
                Some((key, member)) => json!({ "key": key, "member": member, "value": value }),
                None if value == "" => json!({ "key": name, "value": null }),
                None => json!({ "key": name, "value": value }),
            },
            _ => return Ok(()),
        };
        self.manage(bar, "set", change)?;
        Ok(())
    }

    /// Carries out a command from outside, such as `settings open` or `settings section look`.
    fn told(&mut self, bar: &Bar, request: u64, command: &str, args: &[String]) -> io::Result<()> {
        match command {
            "close" => bar.close(&place())?,
            "section" => match args.first().and_then(|name| Page::named(name)) {
                Some(page) => {
                    self.turn(bar, page)?;
                    self.show(bar)?;
                    bar.open(place(), Part::Full)?;
                }
                None => {
                    let all = Page::ALL.map(|(_, name, ..)| name).join(", ");
                    return bar.reply(request, false, format!("which section? {all}"));
                }
            },
            _ => bar.open(place(), Part::Full)?,
        }
        bar.reply(request, true, "")
    }

    fn show_tab(&self, bar: &Bar) -> io::Result<()> {
        let icon =
            Kind::Glyph { icon: "settings".into(), size: TextSize::Body, color: None, breathes: false }
                .into();
        self.send(bar, Part::Tab, icon, CardWidth::S, None)
    }

    fn show(&mut self, bar: &Bar) -> io::Result<()> {
        let mut quick = pages::theme(&self.got, &self.words);
        quick.push(button(self.words.t("all_settings", &[]), "settings", "open").id("all"));
        self.send(bar, Part::Peek, column(1.0, quick), CardWidth::M, None)?;

        let section = |(page, name, word, icon): &(Page, &str, &str, &str)| {
            let chip = chip(self.words.t(word, &[]), icon, *page == self.page, format!("page:{name}"));
            line(0.0, vec![chip.id(format!("page:{name}")).grow()])
        };
        let sections = column(0.5, Page::ALL.iter().map(section).collect()).id("sections");
        let (got, words) = (&self.got, &self.words);
        let page = match self.page {
            Page::Theme => {
                pages::whole_theme(got, words, self.cursors.get_or_insert_with(desktop::cursor_themes))
            }
            // The current theme, which the editor starts from, isn't known yet.
            Page::Editor if got.theme.name.is_empty() => column(0.0, Vec::new()),
            Page::Editor => {
                self.editor.get_or_insert_with(|| Editor::new(got)).page(words, is_installed(PICKER))
            }
            Page::Look => pages::look(got, words, self.fonts.get_or_insert_with(fonts)),
            Page::Bar => pages::bar(got, words),
            Page::Dates => self.dates.page(got, words),
            Page::Units => self.dates.units(got, words),
            Page::Privacy => self.privacy.page(got, words),
            Page::Pills => {
                let (chosen, removing) =
                    (self.chosen.as_deref(), self.removing.as_ref().map(|(instance, _)| instance.as_str()));
                let now = own::Doing {
                    failed: self.failed,
                    chosen,
                    removing,
                    wrong: &self.wrong,
                    adding: self.adding.as_ref(),
                };
                own::page(got, words, &now)
            }
            Page::Keys => {
                got.keys.page(words, self.copied.as_deref() == Some(keys::LINE), self.new_key.as_deref())
            }
            Page::Apps => apps::page(&self.apps, got, words, self.copied.as_deref()),
            Page::Access => self.installs.access(got, words),
            Page::Captures => self.installs.captures(got, words),
            Page::Automations => automations::page(got, words, &self.clock, &self.automations),
        };
        // Each page has an id of its own, so that it is built anew and isn't treated as a change of the page
        // before.
        let page = scroll(22, page);
        let page = page.id(format!("page {:?}", self.page)).grow().back("sections");
        let both = line_aligned(4.0, Align::Start, vec![sections, page]);
        let focus = self.back_to.take().unwrap_or_else(|| self.section());
        self.send(bar, Part::Full, both, CardWidth::L, Some(focus))
    }

    /// Returns the id of the chip for the page that is shown. The keyboard focus starts there.
    fn section(&self) -> String {
        let name = Page::ALL.iter().find(|(page, ..)| *page == self.page).map_or("", |(_, name, ..)| name);
        format!("page:{name}")
    }

    fn send(
        &self,
        bar: &Bar,
        part: Part,
        root: Node,
        width: CardWidth,
        focus: Option<String>,
    ) -> io::Result<()> {
        let name = self.words.t("settings", &[]);
        let style = if part == Part::Full { Style::Panel } else { Style::Card };
        bar.send(&FromPill::Show { place: place(), part, view: View { root, name, width, style, focus } })
    }
}

fn place() -> Place {
    Place::of("settings")
}

fn as_json(value: Option<Value>) -> Json {
    match value {
        Some(Value::Bool(on)) => json!(on),
        Some(Value::Number(n)) => json!(n),
        Some(Value::Text(text)) => json!(text),
        _ => Json::Null,
    }
}

/// Returns the installed fonts, which fontconfig lists.
fn fonts() -> Fonts {
    let families = |of: &str| {
        let out = Command::new("fc-list").args([of, "--format", "%{family[0]}\n"]).output();
        let out = out.map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_else(|e| {
            eprintln!("fc-list can't be started: {e}");
            String::new()
        });
        let mut all: Vec<_> =
            out.lines().map(str::trim).filter(|l| !l.is_empty()).map(ToOwned::to_owned).collect();
        all.sort();
        all.dedup();
        all
    };
    Fonts {
        bar: families(":charset=ee27 f001 f0f36"),
        all: families(":"),
        monospace: families(":spacing=100"),
    }
}
