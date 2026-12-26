//! The settings pill (⚙), with the bar's settings. The peek has the quick ones, which are the themes, and the
//! full card has all of them. It is a pill like any other: it reads and changes the bar's settings through
//! `manage` in the protocol.

mod aids;
mod apps;
mod automations;
mod captures;
mod dates;
mod desktop;
mod elements;
mod keys;
mod lens;
mod pages;
mod pill_settings;
mod privacy;
mod setup_pages;
mod share;
mod theme_editor;
mod theme_maker;

use dates::Dates;
use elements::{button, chip, column, line, line_aligned};
use ostrobar_pill::captures::CaptureSummary;
use ostrobar_pill::elements::scrollable;
use ostrobar_pill::{
    Bar, DateTimeFormat, Hello, Program, Start, Texts, Waker, clipboard, is_installed, load_texts,
    notification, run,
};
use ostrobar_protocol::{
    look::{Align, CardWidth, TextSize},
    message::{ElementValue, FromPill, Parcel, Place, Surroundings, ToPill},
    node::{Kind, Node},
    view::{Part, Style, View},
};
use pages::Page;
use privacy::Privacy;
use serde::Deserialize;
use serde_json::{Map, Value as Json, json};
use setup_pages::SetupState;
use std::{
    collections::BTreeMap,
    io,
    process::{Command, ExitCode},
    sync::{Arc, Mutex},
    thread,
    time::Duration,
};
use theme_editor::Editor;

/// The time after which a card that is closed has faded away.
const CARD_FADE_TIME: Duration = Duration::from_millis(500);
const COLOR_PICKER: &str = "hyprpicker";

/// What the bar has told the pill about itself, from the latest answer.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct BarState {
    settings: Map<String, Json>,
    theme: CurrentTheme,
    themes: Vec<Theme>,
    language: String,
    languages: Vec<LanguageName>,
    sizes: Vec<SizeSetting>,
    pills: Vec<pill_settings::Pill>,
    others: Vec<pill_settings::UnusedPill>,
    /// The bars that a pill can be added to.
    bars: Vec<pill_settings::Bar>,
    location_storage: privacy::LocationStorage,
    automations: AutomationState,
    wallpaper: desktop::Wallpaper,
    keys: keys::Keys,
    /// None until the page with the captures has been open.
    captures: Option<CaptureSummary>,
    /// None if the plugin for it isn't loaded.
    lens: Option<lens::LensState>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct AutomationState {
    has_any: bool,
    on: bool,
    active_effects: String,
}

#[derive(Debug, Default, Deserialize)]
struct CurrentTheme {
    name: String,
    light: bool,
    recipe: Option<theme_editor::SavedRecipe>,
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
struct LanguageName {
    code: String,
    name: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SizeSetting {
    key: String,
    min: f64,
    max: f64,
    value: f64,
    is_set_by_user: bool,
}

const STATE_PARTS: [&str; 12] = [
    "settings",
    "theme",
    "themes",
    "language",
    "languages",
    "sizes",
    "pills",
    "locationStorage",
    "automations",
    "wallpaper",
    "keys",
    "lens",
];
/// The bar has to read these from every pill's files, so they are only asked for while the page with the
/// pills is shown.
const PILL_PAGE_PARTS: [&str; 2] = ["others", "bars"];
/// The same for the page with the captures.
const CAPTURE_PAGE_PARTS: [&str; 1] = ["captures"];

/// Returns what only this page needs to know from the bar.
fn extra_state_parts(page: Page) -> &'static [&'static str] {
    match page {
        Page::Pills => &PILL_PAGE_PARTS,
        Page::Captures => &CAPTURE_PAGE_PARTS,
        _ => &[],
    }
}

impl BarState {
    fn is_setting_on(&self, key: &str) -> bool {
        self.settings.get(key) == Some(&Json::Bool(true))
    }

    /// Whether `key` is true inside one of the config's objects.
    fn is_nested_setting_on(&self, object: &str, key: &str) -> bool {
        self.settings.get(object).and_then(|object| object.get(key)) == Some(&Json::Bool(true))
    }

    fn text_setting(&self, key: &str) -> String {
        self.settings.get(key).and_then(Json::as_str).unwrap_or_default().into()
    }

    fn member_text(&self, object: &str, key: &str) -> String {
        self.settings
            .get(object)
            .and_then(|object| object.get(key))
            .and_then(Json::as_str)
            .unwrap_or_default()
            .into()
    }

    fn automation_list(&self) -> &[Json] {
        self.settings.get("automations").and_then(Json::as_array).map(Vec::as_slice).unwrap_or_default()
    }

    /// Returns the names of the bar's modes.
    fn mode_names(&self) -> Vec<String> {
        let modes = self.settings.get("modes").and_then(Json::as_object);
        modes.into_iter().flatten().map(|(name, _)| name.clone()).collect()
    }
}

/// The font families that the user can choose.
#[derive(Debug, Default)]
pub struct InstalledFonts {
    /// The fonts that also contain the bar's icons, which are some of the characters in a Nerd Font.
    bar: Vec<String>,
    all: Vec<String>,
    monospace: Vec<String>,
}

struct SettingsPill {
    texts: Texts,
    bar_state: BarState,
    page: Page,
    /// The pill whose settings are shown: its instance, or the name of the pill if there can be several of
    /// it.
    open_pill: Option<String>,
    addition: Option<pill_settings::PillAddition>,
    /// The instance that the user has been asked about removing, and the setting that tells it apart.
    pill_to_remove: Option<(String, Json)>,
    /// Whether the last change failed.
    has_failed: bool,
    invalid_action: pill_settings::InvalidAction,
    dates: Dates,
    privacy: Privacy,
    /// The request about the user's places that is waiting for an answer, and the key of the text to show if
    /// it fails.
    location_request: Option<(u64, &'static str)>,
    date_time_format: DateTimeFormat,
    automation_draft: automations::Draft,
    /// The theme editor, while its page is shown.
    editor: Option<Editor>,
    /// The edited theme that is being saved.
    theme_save: Option<ThemeSave>,
    /// The theme was saved under a name. A screen reader says so when the page has been shown again, because
    /// it stops talking when the keyboard focus moves.
    is_theme_saved: bool,
    /// The action that was last given a key, such as "bar/bar.left".
    new_key_action: Option<String>,
    color_pick: Option<ColorPick>,
    waker: Waker,
    /// The id of the node that gets the keyboard focus next time the card is shown, if the node that had it
    /// is gone.
    next_focus_id: Option<String>,
    /// The installed fonts, once they have been looked for.
    fonts: Option<InstalledFonts>,
    cursor_themes: Option<Vec<String>>,
    /// The apps that can follow the theme, once the bar has answered. `apps_request` is the request, and
    /// `copied_line_id` further down is the app whose line was copied.
    apps: Vec<apps::ThemedApp>,
    apps_request: u64,
    /// What the set-up has set up, asked for in the same way as the apps.
    setup_state: SetupState,
    /// Hiding something new has just hidden the bar or the popups again. It is said on the page.
    has_hidden_again: bool,
    setup_request: u64,
    copied_line_id: Option<String>,
    /// The name under which the pill is a receiver of pictures. None while the wallpaper doesn't follow the
    /// theme.
    receiver_label: Option<String>,
    received_pictures: share::ReceivedPictures,
    /// The accessibility aids that have a switch.
    aid_switches: aids::AidSwitches,
    /// The pictures that are being written to the config, by the request that writes them.
    pending_pictures: BTreeMap<u64, PendingPicture>,
    last_request: u64,
    /// The latest request for the bar's state. The answer to an older one is ignored.
    state_request: u64,
}

/// A colour that the user is picking from the screen, while the card is closed.
struct ColorPick {
    color_name: String,
    /// The colour, once the picker program has ended. It is empty if the user didn't pick one.
    color: Arc<Mutex<Option<String>>>,
}

struct ThemeSave {
    request: u64,
    is_named: bool,
    /// The same theme without its name, if the user has left the editor since. It is saved if the name is refused.
    unnamed_theme: Option<Json>,
}

struct PendingPicture {
    /// The request from the sender, which the receipt answers.
    sender_request: u64,
    parcel_id: String,
    picture: share::ReceivedPicture,
    receipt_text: String,
}

fn main() -> ExitCode {
    run::<SettingsPill>()
}

impl Program for SettingsPill {
    fn start(bar: &Bar, Start { surroundings, state_folder: folder, waker, .. }: Start) -> io::Result<Self> {
        let mut pill = Self {
            texts: load_texts(&surroundings),
            bar_state: BarState::default(),
            page: Page::Theme,
            open_pill: None,
            addition: None,
            pill_to_remove: None,
            has_failed: false,
            invalid_action: None,
            dates: Dates::default(),
            privacy: Privacy::default(),
            location_request: None,
            date_time_format: DateTimeFormat::new(&surroundings, &Map::new()),
            automation_draft: automations::Draft::default(),
            editor: None,
            theme_save: None,
            is_theme_saved: false,
            new_key_action: None,
            color_pick: None,
            waker,
            next_focus_id: None,
            fonts: None,
            cursor_themes: None,
            apps: Vec::new(),
            apps_request: 0,
            setup_state: SetupState::default(),
            has_hidden_again: false,
            setup_request: 0,
            copied_line_id: None,
            receiver_label: None,
            received_pictures: share::ReceivedPictures::read(folder.join("wallpaper-share.json")),
            aid_switches: aids::AidSwitches::read(folder.join("aids.json")),
            pending_pictures: BTreeMap::new(),
            last_request: 0,
            state_request: 0,
        };
        pill.dates.set_surroundings(&surroundings);
        pill.send_hello(bar)?;
        pill.show_tab(bar)?;
        pill.request_state(bar)?;
        Ok(pill)
    }

    fn handle_message(&mut self, bar: &Bar, message: ToPill) -> io::Result<()> {
        match message {
            ToPill::Surroundings { surroundings } => {
                self.update_surroundings(&surroundings);
                self.show_tab(bar)?;
            }
            // The bar doesn't say when a pill gets or loses its card, so everything is asked for again when
            // the card opens.
            ToPill::BarChanged | ToPill::Opened { part: Part::Full, .. } => {
                self.request_state(bar)?;
                self.request_page_data(bar)?;
            }
            // The card is only closed while the user picks a colour, so nothing is reset.
            ToPill::Closed { .. } if self.color_pick.is_some() => {}
            ToPill::Closed { .. } => {
                self.save_and_leave_editor(bar)?;
                self.dates.reset();
                self.privacy = Privacy::default();
                self.automation_draft = automations::Draft::default();
                (self.is_theme_saved, self.new_key_action) = (false, None);
                // More of them may be installed before the card is opened next time.
                (self.fonts, self.cursor_themes, self.copied_line_id) = (None, None, None);
            }
            ToPill::Managed { request, result }
                if self.location_request.is_some_and(|(place_request, _)| place_request == request) =>
            {
                self.handle_location_result(bar, result.is_ok())?;
            }
            ToPill::Managed { request, result } if self.pending_pictures.contains_key(&request) => {
                self.handle_picture_result(bar, request, result.map(drop))?;
            }
            ToPill::Managed { request, result }
                if self.theme_save.as_ref().is_some_and(|save| save.request == request) =>
            {
                self.handle_theme_saved(bar, result)?;
            }
            ToPill::Managed { request, result } => match result {
                Ok(answer) if request == self.state_request => {
                    self.bar_state = serde_json::from_value(answer).unwrap_or_default();
                    // Another pill may have got the same instance name since, so the id has to match too.
                    let pills = &self.bar_state.pills;
                    self.pill_to_remove.take_if(|(instance, id)| {
                        !pills
                            .iter()
                            .any(|pill| pill.instance == *instance && pill.identifying_setting() == *id)
                    });
                    if self.editor.as_ref().is_some_and(|editor| editor.is_outdated(&self.bar_state)) {
                        self.editor = None;
                    }
                    self.update_receiver(bar)?;
                    self.show_card_and_peek(bar)?;
                    if std::mem::take(&mut self.is_theme_saved) {
                        self.announce(bar, self.texts.t("the_theme_is_saved", &[]))?;
                    }
                }
                Ok(answer) if request == self.apps_request => {
                    self.apps = serde_json::from_value(answer).unwrap_or_default();
                    self.show_card_and_peek(bar)?;
                }
                Ok(answer) if request == self.setup_request => {
                    self.setup_state = serde_json::from_value(answer).unwrap_or_default();
                    self.show_card_and_peek(bar)?;
                }
                Ok(_) => {}
                Err(problem) => {
                    eprintln!("the bar didn't: {problem}");
                    if [self.state_request, self.apps_request, self.setup_request].contains(&request) {
                        return Ok(());
                    }
                    if self.page == Page::Pills {
                        self.has_failed = true;
                        self.show_card_and_peek(bar)?;
                    }
                    // Only that page shows it, and there it may be out of sight.
                    self.announce(bar, self.texts.t("it_wasn_t_saved", &[]))?;
                    // Some changes are shown before the bar has answered. This shows what is saved again.
                    self.request_state(bar)?;
                }
            },
            ToPill::ShowSettings { pill, instance } => {
                let is_one_of_several = self
                    .bar_state
                    .pills
                    .iter()
                    .any(|candidate| candidate.pill == pill && candidate.id_setting.is_some());
                self.open_pill = Some(if is_one_of_several { pill } else { instance });
                self.switch_page(bar, Page::Pills)?;
                self.show_card_and_peek(bar)?;
                bar.open_card(card_place(), Part::Full)?;
            }
            ToPill::Action { action, value, .. } => self.handle_action(bar, &action, value)?,
            ToPill::Parcel { request, receiver, id, parcel, .. } if receiver == share::RECEIVER_ID => {
                self.receive_picture(bar, request, id, &parcel)?;
            }
            ToPill::ParcelState { request, id, .. } => {
                let state = self.received_pictures.parcel_state(&id, &self.bar_state);
                bar.send(&FromPill::ParcelState { request, state })?;
            }
            ToPill::Withdraw { id, .. } => {
                if let Some(theme_pictures) = self.received_pictures.take_back(&id, &self.bar_state) {
                    self.save_wallpaper_pictures(bar, theme_pictures)?;
                }
            }
            ToPill::Call { request, command, args } => self.run_command(bar, request, &command, &args)?,
            _ => {}
        }
        Ok(())
    }

    fn update(&mut self, bar: &Bar) -> io::Result<()> {
        self.handle_picked_color(bar)
    }
}

impl SettingsPill {
    fn update_surroundings(&mut self, surroundings: &Surroundings) {
        self.texts = load_texts(surroundings);
        self.date_time_format = DateTimeFormat::new(surroundings, &Map::new());
        self.dates.set_surroundings(surroundings);
    }

    /// Has a screen reader say something that the card doesn't show where the keyboard is.
    fn announce(&self, bar: &Bar, text: String) -> io::Result<()> {
        bar.send(&FromPill::Announce { place: card_place(), text })
    }

    fn send_hello(&self, bar: &Bar) -> io::Result<()> {
        bar.send_hello_with(Hello {
            commands: &["open", "close", "section"],
            manages_bar: true,
            receivers: self.receiver_label.clone().map(share::wallpaper_receiver).into_iter().collect(),
            ..Hello::default()
        })
    }

    /// Offers to receive pictures, but only while the wallpaper follows the theme.
    fn update_receiver(&mut self, bar: &Bar) -> io::Result<()> {
        let receiver_label =
            self.bar_state.is_app_themed("wallpaper").then(|| self.texts.t("wallpaper", &[]));
        if receiver_label == self.receiver_label {
            return Ok(());
        }
        self.receiver_label = receiver_label;
        self.send_hello(bar)
    }

    /// Writes a picture that another pill has sent into the config. The sender gets its receipt when that is
    /// done, in [`Self::handle_picture_result`].
    fn receive_picture(
        &mut self,
        bar: &Bar,
        request: u64,
        parcel_id: String,
        parcel: &Parcel,
    ) -> io::Result<()> {
        let refuse =
            |problem: &str| bar.send(&FromPill::Receipt { request, info: None, reason: problem.into() });
        let path = match share::SentPictures::read(&parcel.data) {
            share::SentPictures::One(path) if !self.bar_state.theme.name.is_empty() => path,
            share::SentPictures::Many => {
                let problem = self.texts.t("wallpaper_one_picture", &[]);
                notification::show("image-x-generic", false, &self.texts.t("wallpaper", &[]), &problem);
                return refuse(&problem);
            }
            _ => return refuse("no picture there"),
        };
        let picture = self.received_pictures.new_picture(&parcel_id, path, &self.bar_state);
        let current_theme =
            self.bar_state.themes.iter().find(|theme| theme.name == self.bar_state.theme.name);
        let theme_name =
            current_theme.map_or_else(String::new, |theme| format!("{} {}", theme.title, theme.variant));
        let receipt_text = self.texts.t("wallpaper_for", &[("theme", theme_name.into())]);
        let config_request = self.save_wallpaper_pictures(bar, picture.theme_pictures(&self.bar_state))?;
        self.pending_pictures.insert(
            config_request,
            PendingPicture { sender_request: request, parcel_id, picture, receipt_text },
        );
        Ok(())
    }

    fn handle_picture_result(
        &mut self,
        bar: &Bar,
        config_request: u64,
        result: Result<(), String>,
    ) -> io::Result<()> {
        let Some(PendingPicture { sender_request, parcel_id, picture, receipt_text }) =
            self.pending_pictures.remove(&config_request)
        else {
            return Ok(());
        };
        let (info, problem) = match result {
            Ok(()) => {
                self.received_pictures.add(parcel_id, picture, &self.bar_state);
                (Some(receipt_text), String::new())
            }
            Err(problem) => (None, problem),
        };
        bar.send(&FromPill::Receipt { request: sender_request, info, reason: problem })?;
        // Whether it worked or not, this gets the wallpaper as it is now.
        self.request_state(bar)
    }

    fn save_wallpaper_pictures(&mut self, bar: &Bar, theme_pictures: Json) -> io::Result<u64> {
        let change = json!({ "key": "wallpaper", "member": "pictures", "value": theme_pictures });
        let request = self.send_request(bar, "set", change)?;
        // This is changed here at once, so that another change made before the bar answers starts from it.
        let wallpaper = self.bar_state.settings.entry("wallpaper").or_insert_with(|| json!({}));
        if let Some(wallpaper) = wallpaper.as_object_mut() {
            wallpaper.insert("pictures".into(), theme_pictures);
        }
        Ok(request)
    }

    /// Asks for the apps or for what is set up, while a page that shows them is open. An app may have been
    /// installed or its config changed.
    fn request_page_data(&mut self, bar: &Bar) -> io::Result<()> {
        if self.page == Page::Apps {
            self.apps_request = self.send_request(bar, "apps", Json::Null)?;
        }
        // The page with the pills only needs the command that starts the set-up.
        let has_command = self.page == Page::Pills && self.setup_state.has_command();
        if matches!(self.page, Page::Accessibility | Page::Captures | Page::Pills) && !has_command {
            self.setup_request = self.send_request(bar, "setUp", Json::Null)?;
        }
        Ok(())
    }

    /// Carries out an action in one of the automations. The whole list is written to the config, with one
    /// automation per line.
    fn change_automation(&mut self, bar: &Bar, action: &str, value: Option<ElementValue>) -> io::Result<()> {
        let mut automations = self.bar_state.automation_list().to_vec();
        match automations::handle_action(
            &mut automations,
            action,
            &to_json(value),
            &mut self.automation_draft,
            &self.bar_state,
        ) {
            Some(automations::ActionResult::Changed) => {}
            Some(automations::ActionResult::OnlyFormChanged) => return self.show_card_and_peek(bar),
            None => return Ok(()),
        }
        let text_values = (action == "add").then(|| [("index", automations.len().into())]);
        let new_value = if automations.is_empty() { Json::Null } else { Json::Array(automations) };
        if new_value.is_null() {
            // Without automations there is nothing to follow, so the setting for that is removed as well.
            self.send_request(bar, "set", json!({ "key": "automationsOn", "value": null }))?;
        }
        self.send_request(bar, "set", json!({ "key": "automations", "value": new_value }))?;
        // This is changed here at once, so that another change made before the bar answers starts from it.
        self.bar_state.settings.insert("automations".into(), new_value);
        self.show_card_and_peek(bar)?;
        text_values.map_or(Ok(()), |text_values| {
            self.announce(bar, self.texts.t("automation_is_added", &text_values))
        })
    }

    /// Switches to another page.
    fn switch_page(&mut self, bar: &Bar, page: Page) -> io::Result<()> {
        if page != self.page {
            self.save_and_leave_editor(bar)?;
            self.new_key_action = None;
        }
        if !extra_state_parts(page).is_empty() && self.page != page {
            self.page = page;
            self.request_state(bar)?;
        }
        self.page = page;
        self.request_page_data(bar)
    }

    /// Carries out an action in the theme editor. The bar shows the result at once.
    fn handle_editor_action(
        &mut self,
        bar: &Bar,
        action: &str,
        value: Option<&ElementValue>,
    ) -> io::Result<()> {
        let Some(editor) = &mut self.editor else { return Ok(()) };
        let old_preview = editor.preview();
        match editor.handle_action(action, value) {
            None => return Ok(()),
            Some(theme_editor::ActionResult::Redraw) => {}
            Some(theme_editor::ActionResult::MoveFocus(node_id)) => self.next_focus_id = Some(node_id),
            Some(theme_editor::ActionResult::PickFromScreen(color_name)) => {
                return self.pick_color(bar, color_name);
            }
            Some(theme_editor::ActionResult::Save { is_named }) => return self.save_theme(bar, is_named),
            Some(theme_editor::ActionResult::Cancel(theme)) => {
                self.editor = None;
                self.send_request(bar, "preview", Json::Null)?;
                if let Some(theme) = theme {
                    self.send_request(bar, "set", json!({ "key": "theme", "value": theme }))?;
                }
                return self.show_card_and_peek(bar);
            }
        }
        let preview = editor.preview();
        if preview != old_preview {
            self.send_request(bar, "preview", preview)?;
        }
        self.show_card_and_peek(bar)
    }

    fn save_theme(&mut self, bar: &Bar, is_named: bool) -> io::Result<()> {
        let Some(editor) = self.editor.as_mut().filter(|editor| editor.has_changes) else { return Ok(()) };
        let theme = editor.theme_to_save(is_named);
        // A name may be refused, and then the theme still has to be saved.
        editor.has_changes = is_named;
        self.send_theme(bar, theme, is_named)
    }

    fn send_theme(&mut self, bar: &Bar, theme: Json, is_named: bool) -> io::Result<()> {
        let request = self.send_request(bar, "saveTheme", theme)?;
        self.theme_save = Some(ThemeSave { request, is_named, unnamed_theme: None });
        Ok(())
    }

    fn handle_theme_saved(&mut self, bar: &Bar, result: Result<Json, String>) -> io::Result<()> {
        let Some(ThemeSave { is_named, unnamed_theme, .. }) = self.theme_save.take() else { return Ok(()) };
        if let Some(theme) = unnamed_theme {
            return if result.is_err() { self.send_theme(bar, theme, false) } else { Ok(()) };
        }
        let Some(editor) = &mut self.editor else {
            result.err().iter().for_each(|problem| eprintln!("the theme isn't kept: {problem}"));
            return Ok(());
        };
        let is_saved = result.is_ok();
        match result {
            // The editor starts again from the saved theme, when the bar tells about it.
            Ok(_) if is_named => (self.editor, self.is_theme_saved) = (None, true),
            Ok(theme) => editor.handle_saved(theme.get("theme").and_then(Json::as_str).unwrap_or_default()),
            Err(problem) => (editor.problem, editor.has_changes) = (problem, true),
        }
        // If the theme was saved under a name, the page is shown again when [`ToPill::Changed`] comes.
        if self.editor.is_none() {
            return Ok(());
        }
        self.show_card_and_peek(bar)?;
        if is_saved { self.announce(bar, self.texts.t("the_theme_is_saved", &[])) } else { Ok(()) }
    }

    /// Saves the edited theme, but not a colour that is still in the picker.
    fn save_and_leave_editor(&mut self, bar: &Bar) -> io::Result<()> {
        match (&self.editor, self.theme_save.as_mut().filter(|save| save.is_named)) {
            // It is already being saved under a name.
            (Some(editor), Some(save)) => save.unnamed_theme = Some(editor.theme_to_save(false)),
            _ => self.save_theme(bar, false)?,
        }
        if self.editor.take().is_some_and(|editor| editor.is_previewing()) {
            self.send_request(bar, "preview", Json::Null)?;
        }
        Ok(())
    }

    /// Picks a colour from the screen. The card is closed first, so that the user can also pick from what is
    /// under it.
    fn pick_color(&mut self, bar: &Bar, color_name: String) -> io::Result<()> {
        if self.color_pick.is_some() {
            return Ok(());
        }
        let color = Arc::new(Mutex::new(None));
        let (shared_color, waker) = (color.clone(), self.waker.clone());
        thread::spawn(move || {
            thread::sleep(CARD_FADE_TIME);
            let output = Command::new(COLOR_PICKER).args(["-f", "hex"]).output();
            let picked_color = output
                .map(|output| String::from_utf8_lossy(&output.stdout).trim().to_owned())
                .unwrap_or_else(|e| {
                    eprintln!("{COLOR_PICKER} can't be started: {e}");
                    String::new()
                });
            if let Ok(mut shared_color) = shared_color.lock() {
                *shared_color = Some(picked_color);
            }
            waker.wake();
        });
        self.color_pick = Some(ColorPick { color_name, color });
        bar.close_card_for_window(&card_place())
    }

    fn handle_picked_color(&mut self, bar: &Bar) -> io::Result<()> {
        let Some(color) = self.color_pick.as_ref().and_then(|picking| picking.color.lock().ok()?.take())
        else {
            return Ok(());
        };
        let (Some(ColorPick { color_name, .. }), Some(editor)) = (self.color_pick.take(), &mut self.editor)
        else {
            return Ok(());
        };
        editor.use_color(&color_name, &color);
        let preview = editor.preview();
        self.send_request(bar, "preview", preview)?;
        self.next_focus_id = Some(format!("editor:screen:{color_name}"));
        self.show_card_and_peek(bar)?;
        bar.open_card(card_place(), Part::Full)
    }

    fn send_request(&mut self, bar: &Bar, command: &str, data: Json) -> io::Result<u64> {
        self.last_request += 1;
        bar.send(&FromPill::Manage { request: self.last_request, command: command.into(), data })?;
        Ok(self.last_request)
    }

    fn request_state(&mut self, bar: &Bar) -> io::Result<()> {
        let extra_parts = extra_state_parts(self.page);
        self.state_request = self.send_request(bar, "get", json!([&STATE_PARTS, extra_parts].concat()))?;
        Ok(())
    }

    /// Changes one of a pill's own settings to what the user chose or typed.
    fn set_pill_setting(&mut self, bar: &Bar, action: &str, target: &str, input: &Json) -> io::Result<()> {
        let Some((pill, key)) = pill_settings::find_setting(&self.bar_state.pills, target) else {
            return Ok(());
        };
        let value = pill.parse_value(key, input);
        let value = value.filter(|value| {
            pill.can_have_value(key, value.as_str().unwrap_or_default(), &self.bar_state.pills)
        });
        let change = value.map(|value| pill_settings::setting_change(pill, key, value));
        let invalid_action = change.is_none().then(|| action.to_owned());
        if invalid_action != self.invalid_action {
            self.invalid_action = invalid_action;
            self.show_card_and_peek(bar)?;
        }
        match change {
            Some(change) => self.send_request(bar, "setPill", change).map(drop),
            None => Ok(()),
        }
    }

    /// Moves one of a pill's entries from one row to another. If `new_row` is None, the entry is removed from the
    /// config.
    fn move_pill(
        &mut self,
        bar: &Bar,
        instance: &str,
        old_row: Option<&str>,
        new_row: Option<&str>,
    ) -> io::Result<()> {
        let Some(pill) = self.bar_state.pills.iter().find(|candidate| candidate.instance == instance) else {
            return Ok(());
        };
        let change = json!({ "pill": pill.pill, "instance": instance, "identifyingSettings": pill.identifying_setting(), "from": old_row, "row": new_row });
        self.send_request(bar, "changeEntry", change).map(drop)
    }

    /// Sends a request about the user's places. The answer may take a while, because the user may have to
    /// unlock the keyring. `failure_text_key` is the key of the text to show if it fails.
    fn request_location_change(
        &mut self,
        bar: &Bar,
        command: &str,
        data: Json,
        failure_text_key: &'static str,
    ) -> io::Result<()> {
        self.privacy = Privacy::default();
        self.location_request = Some((self.send_request(bar, command, data)?, failure_text_key));
        self.show_card_and_peek(bar)
    }

    /// Shows the result of a request about the places.
    fn handle_location_result(&mut self, bar: &Bar, has_succeeded: bool) -> io::Result<()> {
        let Some((_, failure_text_key)) = self.location_request.take() else { return Ok(()) };
        let is_forget_request = failure_text_key == privacy::PLACES_NOT_FORGOTTEN;
        self.privacy.result_text_key = if has_succeeded {
            is_forget_request.then_some(privacy::FORGOTTEN)
        } else {
            Some(failure_text_key)
        };
        self.show_card_and_peek(bar)?;
        self.request_state(bar)
    }

    fn handle_action(&mut self, bar: &Bar, action: &str, value: Option<ElementValue>) -> io::Result<()> {
        self.has_failed = false;
        if let Some(target) = action.strip_prefix("own:") {
            let input = match value {
                Some(ElementValue::Bool(is_on)) => json!(is_on),
                Some(ElementValue::Text(text)) => json!(text),
                _ => return Ok(()),
            };
            return self.set_pill_setting(bar, action, target, &input);
        }
        if let Some(action) = action.strip_prefix("auto:") {
            return self.change_automation(bar, action, value);
        }
        if let Some(action) = action.strip_prefix("editor:") {
            return self.handle_editor_action(bar, action, value.as_ref());
        }
        if let Some(aid) = action.strip_prefix("aid:").and_then(aids::Aid::from_name) {
            let change =
                self.aid_switches.switch_aid(aid, value == Some(ElementValue::Bool(true)), &self.bar_state);
            return self.send_request(bar, "set", change).map(drop);
        }
        if let Some(target) = action.strip_prefix("default:") {
            let Some((pill, key)) = pill_settings::find_setting(&self.bar_state.pills, target) else {
                return Ok(());
            };
            let change = pill_settings::setting_change(pill, key, Json::Null);
            return self.send_request(bar, "setPill", change).map(drop);
        }
        if self.handle_exact_action(bar, action, value.as_ref())? {
            return Ok(());
        }
        // A key is used exactly as it is written, so this comes before texts such as "true" are converted
        // below.
        if let Some((command @ ("key" | "unkey"), target)) = action.split_once(':') {
            self.new_key_action = (command == "key").then(|| target.to_owned());
            let change = match &value {
                Some(ElementValue::Text(key)) if command == "key" => {
                    self.bar_state.keys.with_key(target, key)
                }
                _ => self.bar_state.keys.without_key(target),
            };
            return change.map_or(Ok(()), |change| self.send_request(bar, "setKeys", change).map(drop));
        }
        // The value of a choice is always a text, also for on and off.
        let value = match to_json(value) {
            Json::String(text) => text.parse::<bool>().map_or_else(|_| json!(text), |is_on| json!(is_on)),
            value => value,
        };
        let (kind, target) = action.split_once(':').unwrap_or((action, ""));
        self.handle_prefixed_action(bar, kind, target, value)
    }

    /// Carries out the actions that are identified by their whole name. Returns false if the action is one
    /// for `handle_prefixed_action`.
    fn handle_exact_action(
        &mut self,
        bar: &Bar,
        action: &str,
        value: Option<&ElementValue>,
    ) -> io::Result<bool> {
        match (action, value) {
            ("typing", Some(ElementValue::Text(text))) => {
                self.dates.typed_pattern = Some(text.clone());
                self.show_card_and_peek(bar)?;
            }
            ("pattern", Some(ElementValue::Text(text))) => {
                let Some(pattern) = dates::clean_pattern(text) else { return Ok(true) };
                let change = json!({ "key": "dateTime", "member": "date", "value": pattern });
                self.send_request(bar, "set", change)?;
            }
            ("set:dateTime.date", Some(ElementValue::Text(format))) => {
                self.dates.reset();
                self.dates.is_own_chosen = format == dates::OWN_PATTERN;
                if !self.dates.is_own_chosen {
                    // The other formats are saved like any other setting.
                    return Ok(false);
                }
                self.show_card_and_peek(bar)?;
            }
            ("atHome", Some(ElementValue::Text(is_home))) => {
                self.request_location_change(
                    bar,
                    "location",
                    json!({ "atHome": is_home == "true" }),
                    privacy::KEYRING_LOCKED,
                )?;
            }
            ("intoKeyring", _) => {
                self.request_location_change(bar, "location", json!(action), privacy::KEYRING_LOCKED)?
            }
            ("forget", _) => {
                self.request_location_change(bar, "forgetUser", Json::Null, privacy::PLACES_NOT_FORGOTTEN)?
            }
            ("lens:on", Some(ElementValue::Bool(is_on))) => {
                self.send_request(bar, "lens", json!(if *is_on { "on" } else { "off" }))?;
            }
            ("askForget" | "keepIt", _) => {
                self.privacy = Privacy { is_confirming: action == "askForget", result_text_key: None };
                self.show_card_and_peek(bar)?;
            }
            ("set:automationsOn", Some(ElementValue::Bool(true))) => {
                let change = json!({ "key": "automationsOn", "value": null });
                self.send_request(bar, "set", change)?;
            }
            // On is the default for these, so the setting is removed from the config.
            (
                "set:dateTime.weekNumbers" | "set:nightLightExceptions.fullscreen",
                Some(ElementValue::Bool(true)),
            ) => {
                let (key, member) = action.trim_start_matches("set:").split_once('.').unwrap_or_default();
                let change = json!({ "key": key, "member": member, "value": null });
                self.send_request(bar, "set", change)?;
            }
            ("pausedBy", Some(ElementValue::Text(typed_apps))) => {
                let apps: Vec<_> =
                    typed_apps.split(',').map(str::trim).filter(|app| !app.is_empty()).collect();
                let apps = if apps.is_empty() { Json::Null } else { json!(apps) };
                let change = json!({ "key": "nightLightExceptions", "member": "apps", "value": apps });
                self.send_request(bar, "set", change)?;
            }
            ("picture" | "restore:picture", _) => {
                let path = match value {
                    Some(ElementValue::Text(path)) => path.as_str(),
                    _ => "",
                };
                let pictures = self.bar_state.pictures_with_own(path);
                self.save_wallpaper_pictures(bar, pictures)?;
            }
            ("restore:cursor", _) => {
                for key in ["cursorTheme", "cursorColor", "cursorOutline"] {
                    self.send_request(bar, "set", json!({ "key": key, "value": null }))?;
                }
            }
            _ => return Ok(false),
        }
        Ok(true)
    }

    /// Carries out the actions that say after a colon what they are about, such as `page:look` or
    /// `set:barEdge`.
    fn handle_prefixed_action(&mut self, bar: &Bar, kind: &str, target: &str, value: Json) -> io::Result<()> {
        let change = match kind {
            "page" => {
                self.switch_page(bar, Page::from_name(target).unwrap_or(self.page))?;
                return self.show_card_and_peek(bar);
            }
            "copy" => {
                let Some(line) = apps::missing_line(&self.apps, target) else { return Ok(()) };
                clipboard::copy_text(line.to_owned());
                self.copied_line_id = Some(target.into());
                return self.show_card_and_peek(bar);
            }
            "copyLine" => {
                let Some(line) = self.bar_state.keys.missing_line() else { return Ok(()) };
                clipboard::copy_text(line.to_owned());
                self.copied_line_id = Some(keys::COPIED_LINE_ID.into());
                return self.show_card_and_peek(bar);
            }
            "setUp" => return self.start_setup_step(bar, target),
            "captures" | "capturedPill" | "capturedApp" | "hideSuggested" | "onlyChosenApps"
            | "chosenApp" | "sharedScreen" => {
                return self.change_captures(bar, kind, target, &value);
            }
            // Esc on a page sends this, and the keyboard focus goes back to the chip of that page.
            "sections" => return bar.open_card(card_place(), Part::Full),
            "pill" => {
                self.open_pill =
                    if self.open_pill.as_deref() == Some(target) { None } else { Some(target.into()) };
                self.invalid_action = None;
                return self.show_card_and_peek(bar);
            }
            // If the pill is moved to nowhere from its only place, the user is asked first.
            "place" => {
                let Some((instance, old_row)) = target.split_once(':') else { return Ok(()) };
                let new_row = value.as_str().filter(|row| !row.is_empty());
                if new_row == Some(old_row) {
                    return Ok(());
                }
                let pill = self.bar_state.pills.iter().find(|pill| pill.instance == instance);
                if new_row.is_none() && pill.is_none_or(|pill| pill.rows.len() < 2) {
                    self.pill_to_remove = pill.map(|pill| (instance.to_owned(), pill.identifying_setting()));
                    return self.show_card_and_peek(bar);
                }
                self.pill_to_remove = None;
                self.show_card_and_peek(bar)?;
                return self.move_pill(bar, instance, Some(old_row), new_row);
            }
            // An empty name means that the pill stays.
            "removing" => {
                let pill = self.bar_state.pills.iter().find(|pill| pill.instance == target);
                self.pill_to_remove = pill.map(|pill| (target.to_owned(), pill.identifying_setting()));
                return self.show_card_and_peek(bar);
            }
            "unplace" => {
                let removed_pill = self.pill_to_remove.take().filter(|(instance, _)| instance == target);
                return removed_pill.map_or(Ok(()), |_| self.move_pill(bar, target, None, None));
            }
            "placeNew" => {
                self.addition = None;
                let placement = target
                    .split_once('/')
                    .and_then(|(pill, row)| pill_settings::new_instance(&self.bar_state.pills, pill, row));
                self.show_card_and_peek(bar)?;
                return placement
                    .map_or(Ok(()), |placement| self.send_request(bar, "changeEntry", placement).map(drop));
            }
            "add" => {
                let addition = pill_settings::PillAddition { pill: target.into(), bar: None };
                self.addition = Some(addition).filter(|addition| !addition.pill.is_empty());
                return self.show_card_and_peek(bar);
            }
            "addTo" => {
                self.addition.iter_mut().for_each(|addition| addition.bar = Some(target.into()));
                return self.show_card_and_peek(bar);
            }
            // The button that adds a pill for its services sends no value, and that means on.
            "service" => {
                let service_change = json!({ "pill": target, "on": value != false });
                return self.send_request(bar, "setService", service_change).map(drop);
            }
            "extra" => {
                json!({ "key": "extras", "member": target, "value": if value == true { value } else { Json::Null } })
            }
            "open" => return bar.open_card(card_place(), Part::Full),
            "config" | "privacy" => {
                self.send_request(bar, "open", json!(kind))?;
                return bar.close_card_for_window(&card_place());
            }
            "theme" => json!({ "key": "theme", "value": target }),
            "size" => json!({ "key": "look", "member": target, "value": value }),
            "reset" => json!({ "key": "look", "member": target, "value": null }),
            "set" => match target.split_once('.') {
                // An empty value means that the user has no setting of their own, so that the theme's or the
                // default is used.
                Some((key, member)) if value == "" => json!({ "key": key, "member": member, "value": null }),
                Some((key, member)) => json!({ "key": key, "member": member, "value": value }),
                None if value == "" => json!({ "key": target, "value": null }),
                None => json!({ "key": target, "value": value }),
            },
            _ => return Ok(()),
        };
        self.send_request(bar, "set", change)?;
        Ok(())
    }

    /// Changes what captures show.
    fn change_captures(&mut self, bar: &Bar, kind: &str, target: &str, value: &Json) -> io::Result<()> {
        let Some(summary) = &mut self.bar_state.captures else { return Ok(()) };
        let changes = captures::change(summary, kind, target, value);
        self.has_hidden_again = captures::hides_again(&changes);
        for (member, value) in changes {
            self.send_request(bar, "set", json!({ "key": "captures", "member": member, "value": value }))?;
        }
        if kind == "hideSuggested" {
            // The button goes away, and what has changed may be out of sight.
            self.announce(bar, self.texts.t("captures_leave_it_out", &[]))?;
        }
        Ok(())
    }

    /// Starts a step of the set-up in a terminal.
    fn start_setup_step(&mut self, bar: &Bar, target: &str) -> io::Result<()> {
        // `target` is a step of the set-up, sometimes followed by a pill and the row for it.
        let mut step_parts = target.splitn(3, '/');
        let step_option = format!("--{}", step_parts.next().unwrap_or_default());
        let step_arguments: Vec<_> = std::iter::once(step_option.as_str()).chain(step_parts).collect();
        let title = self.texts.t(self.page.title_key(), &[]);
        if self.setup_state.start_step(&step_arguments, &title, &self.texts) {
            self.addition = None;
            // The card is closed so that the terminal gets the keyboard focus.
            return bar.close_card_for_window(&card_place());
        }
        Ok(())
    }

    /// Carries out a command from outside, such as `settings open` or `settings section look`.
    fn run_command(&mut self, bar: &Bar, request: u64, command: &str, args: &[String]) -> io::Result<()> {
        match command {
            "close" => bar.close_card(&card_place())?,
            "section" => match args.first().and_then(|name| Page::from_name(name)) {
                Some(page) => {
                    self.switch_page(bar, page)?;
                    self.show_card_and_peek(bar)?;
                    bar.open_card(card_place(), Part::Full)?;
                }
                None => {
                    let page_names = Page::ALL.map(|(_, name, ..)| name).join(", ");
                    return bar.reply(request, false, format!("which section? {page_names}"));
                }
            },
            _ => bar.open_card(card_place(), Part::Full)?,
        }
        bar.reply(request, true, "")
    }

    fn show_tab(&self, bar: &Bar) -> io::Result<()> {
        let icon =
            Kind::Glyph { icon: "settings".into(), size: TextSize::Body, color: None, breathes: false }
                .into();
        self.send_view(bar, Part::Tab, icon, CardWidth::S, None)
    }

    fn show_card_and_peek(&mut self, bar: &Bar) -> io::Result<()> {
        let mut quick_nodes = pages::themes_and_automations_switch(&self.bar_state, &self.texts);
        quick_nodes.push(button(self.texts.t("all_settings", &[]), "settings", "open").id("all"));
        self.send_view(bar, Part::Peek, column(1.0, quick_nodes), CardWidth::M, None)?;

        let page_chip = |(page, name, title_key, icon): &(Page, &str, &str, &str)| {
            let chip = chip(self.texts.t(title_key, &[]), icon, *page == self.page, format!("page:{name}"));
            line(0.0, vec![chip.id(format!("page:{name}")).grow()])
        };
        let page_menu = column(0.5, Page::ALL.iter().map(page_chip).collect()).id("sections");
        let (bar_state, texts) = (&self.bar_state, &self.texts);
        let page = match self.page {
            Page::Theme => pages::theme_page(
                bar_state,
                texts,
                self.cursor_themes.get_or_insert_with(desktop::installed_cursor_themes),
            ),
            // The current theme, which the editor starts from, isn't known yet.
            Page::Editor if bar_state.theme.name.is_empty() => column(0.0, Vec::new()),
            Page::Editor => self
                .editor
                .get_or_insert_with(|| Editor::new(bar_state))
                .page(texts, is_installed(COLOR_PICKER)),
            Page::Look => {
                pages::look_page(bar_state, texts, self.fonts.get_or_insert_with(find_installed_fonts))
            }
            Page::Bar => pages::bar_page(bar_state, texts),
            Page::Dates => self.dates.dates_page(bar_state, texts),
            Page::Units => self.dates.units_page(bar_state, texts),
            Page::Privacy => self.privacy.page(bar_state, texts),
            Page::Pills => {
                let (open_pill, pill_to_remove) = (
                    self.open_pill.as_deref(),
                    self.pill_to_remove.as_ref().map(|(instance, _)| instance.as_str()),
                );
                let activity = pill_settings::PageActivity {
                    has_failed: self.has_failed,
                    open_pill,
                    pill_to_remove,
                    invalid_action: &self.invalid_action,
                    addition: self.addition.as_ref(),
                };
                pill_settings::page(bar_state, texts, &activity)
            }
            Page::Keys => bar_state.keys.page(
                texts,
                self.copied_line_id.as_deref() == Some(keys::COPIED_LINE_ID),
                self.new_key_action.as_deref(),
            ),
            Page::Apps => apps::page(&self.apps, bar_state, texts, self.copied_line_id.as_deref()),
            Page::Accessibility => self.setup_state.accessibility_page(bar_state, texts),
            Page::Captures => {
                let summary = bar_state.captures.as_ref();
                let is_copied = self.copied_line_id.as_deref() == Some(keys::COPIED_LINE_ID);
                let missing_line = bar_state.keys.missing_line_nodes(texts, is_copied);
                self.setup_state.captures_page(summary, self.has_hidden_again, missing_line, texts)
            }
            Page::Automations => {
                automations::page(bar_state, texts, &self.date_time_format, &self.automation_draft)
            }
        };
        // Each page has an id of its own, so that it is built anew and isn't treated as a change of the page
        // before.
        let page = scrollable(22, page);
        let page = page.id(format!("page {:?}", self.page)).grow().on_escape("sections");
        let content = line_aligned(4.0, Align::Start, vec![page_menu, page]);
        let focus_id = self.next_focus_id.take().unwrap_or_else(|| self.current_chip_id());
        self.send_view(bar, Part::Full, content, CardWidth::L, Some(focus_id))
    }

    /// Returns the id of the chip for the page that is shown. The keyboard focus starts there.
    fn current_chip_id(&self) -> String {
        let name = Page::ALL.iter().find(|(page, ..)| *page == self.page).map_or("", |(_, name, ..)| name);
        format!("page:{name}")
    }

    fn send_view(
        &self,
        bar: &Bar,
        part: Part,
        root: Node,
        width: CardWidth,
        focus_id: Option<String>,
    ) -> io::Result<()> {
        let title = self.texts.t("settings", &[]);
        let style = if part == Part::Full { Style::Panel } else { Style::Card };
        bar.send(&FromPill::Show {
            place: card_place(),
            part,
            view: View { root, title, width, style, focus: focus_id },
        })
    }
}

fn card_place() -> Place {
    Place::for_instance("settings")
}

fn to_json(value: Option<ElementValue>) -> Json {
    match value {
        Some(ElementValue::Bool(is_on)) => json!(is_on),
        Some(ElementValue::Number(number)) => json!(number),
        Some(ElementValue::Text(text)) => json!(text),
        _ => Json::Null,
    }
}

/// Returns the installed fonts, which fontconfig lists.
fn find_installed_fonts() -> InstalledFonts {
    let list_families = |pattern: &str| {
        let output = Command::new("fc-list").args([pattern, "--format", "%{family[0]}\n"]).output();
        let output =
            output.map(|output| String::from_utf8_lossy(&output.stdout).into_owned()).unwrap_or_else(|e| {
                eprintln!("fc-list can't be started: {e}");
                String::new()
            });
        let mut names: Vec<_> =
            output.lines().map(str::trim).filter(|name| !name.is_empty()).map(ToOwned::to_owned).collect();
        names.sort();
        names.dedup();
        names
    };
    InstalledFonts {
        bar: list_families(":charset=ee27 f001 f0f36"),
        all: list_families(":"),
        monospace: list_families(":spacing=100"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn started_pill() -> (Bar, SettingsPill) {
        let mut bar = Bar::stand_in();
        let start = Start::for_test(&mut bar, "settings", json!({})).expect("a start");
        let pill = SettingsPill::start(&bar, start).expect("a pill");
        bar.take_sent();
        (bar, pill)
    }

    /// Returns the requests to the bar since the last call, with their numbers and what they have with them.
    fn sent_requests(bar: &Bar) -> Vec<(String, u64, Json)> {
        let to_request = |message| match message {
            FromPill::Manage { request, command, data } => Some((command, request, data)),
            _ => None,
        };
        bar.take_sent().into_iter().filter_map(to_request).collect()
    }

    #[test]
    fn a_change_that_the_bar_refuses_is_taken_back() {
        let (bar, mut pill) = started_pill();
        pill.change_automation(&bar, "add", None).expect("sent");
        assert_eq!(pill.bar_state.automation_list().len(), 1, "it is shown at once");
        let (command, request, _) = sent_requests(&bar).remove(0);
        assert_eq!(command, "set");
        let refusal = ToPill::Managed { request, result: Err("the disk is full".into()) };
        pill.handle_message(&bar, refusal).expect("handled");
        let commands: Vec<_> = sent_requests(&bar).into_iter().map(|(command, ..)| command).collect();
        assert_eq!(commands, ["get"], "what is really saved is asked for");
    }

    /// Returns the names of the themes that have been saved since the last call, with the numbers of the requests.
    fn saved_themes(bar: &Bar) -> Vec<(u64, String)> {
        let saves = sent_requests(bar).into_iter().filter(|(command, ..)| command == "saveTheme");
        saves
            .map(|(_, request, theme)| (request, theme["name"].as_str().unwrap_or_default().into()))
            .collect()
    }

    #[test]
    fn a_theme_with_a_name_is_saved_once_even_if_the_card_closes_before_the_answer() {
        let (bar, mut pill) = started_pill();
        pill.editor = Some(Editor::new(&pill.bar_state));
        let (hue, name) = (ElementValue::Number(40.0), ElementValue::Text("Meadow".into()));
        for (action, value) in [("hue", Some(&hue)), ("name", Some(&name)), ("save", None)] {
            pill.handle_editor_action(&bar, action, value).expect("changed");
        }
        pill.handle_message(&bar, ToPill::Closed { place: card_place(), by_tab: false }).expect("closed");
        let themes = saved_themes(&bar);
        assert_eq!((themes.len(), themes[0].1.as_str()), (1, "Meadow"));
        let refusal = ToPill::Managed { request: themes[0].0, result: Err("there is one".into()) };
        pill.handle_message(&bar, refusal).expect("handled");
        let themes = saved_themes(&bar);
        assert_eq!((themes.len(), themes[0].1.as_str()), (1, "Current"), "the name was refused");
    }
}
