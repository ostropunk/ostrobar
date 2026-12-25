//! The notification pill: the bell with its list, and popups for new notifications. It is the desktop's
//! notification server.

mod list;
mod mode;
mod note;
mod popups;
mod server;
mod streams;
mod view;
mod window;

use list::NoteList;
use mode::{HeldPart, ModeRules};
use ostrobar_pill::{
    Bar, DateTimeFormat, Program, SentViews, Settings, Start, TemporaryFolder, Texts, file,
    is_not_turned_off, load_texts, now, number_setting, run, web,
};
use ostrobar_protocol::{
    message::{ElementValue, FromPill, Parcel, Place, PointerButton, Popup, Receiver, Surroundings, ToPill},
    view::Part,
};
use popups::PopupQueue;
use serde_json::json;
use server::{AppMessage, Event, Server};
use std::{
    collections::{BTreeMap, BTreeSet},
    io,
    path::PathBuf,
    process::ExitCode,
};
use streams::Stream;
use view::{BellState, NotePlace, ViewBuilder};

const RECEIVER_ID: &str = "notification.dnd";
const DO_NOT_DISTURB_TYPE: &str = "do-not-disturb";
/// The question to other pills about whether they show a notification themselves.
const NOTICE_QUESTION: &str = "notice";
/// The reasons for closing a notification, with the numbers that the desktop's notification standard gives
/// them.
const CLOSED_BY_TIME: u32 = 1;
const CLOSED_BY_USER: u32 = 2;
const CLOSED_BY_APP: u32 = 3;

struct Pill {
    surroundings: Surroundings,
    texts: Texts,
    date_time_format: DateTimeFormat,
    instances: BTreeSet<String>,
    popup_seconds: f64,
    wants_announcements: bool,
    streams: Vec<Stream>,
    server: Server,
    /// The name of another program that gets the notifications instead of this pill.
    other_server: Option<String>,
    note_list: NoteList,
    popup_queue: PopupQueue,
    /// What the bar's mode lets through.
    mode_rules: ModeRules,
    /// Do not disturb is on, so only critical notifications become popups.
    is_quiet: bool,
    quiet_file: PathBuf,
    /// The notification that the user is answering, and where the field for it is.
    reply_field: Option<(i64, NotePlace)>,
    /// The places where the card is open.
    open_places: Vec<Place>,
    /// The groups of popups that the bar shows now.
    shown_groups: BTreeSet<String>,
    /// What a screen reader has already said in the open card about a notification, by its number. Its popup
    /// is then silent, which may come only when the card has closed.
    announced_texts: BTreeMap<i64, String>,
    /// The notifications that other pills have been asked about, by the number of the question.
    asked_notes: BTreeMap<u64, i64>,
    question_count: u64,
    sent_views: SentViews,
}

fn main() -> ExitCode {
    run::<Pill>()
}

/// Returns the number of the notification that an element belongs to. It is a part of the element's id.
fn note_id_of_element(element_id: &str) -> Option<i64> {
    element_id.split(':').nth(1)?.parse().ok()
}

impl Program for Pill {
    fn start(
        bar: &Bar,
        Start { instances, surroundings, state_folder: folder, waker }: Start,
    ) -> io::Result<Self> {
        let quiet_file = folder.join("quiet.json");
        let mut pill = Self {
            texts: load_texts(&surroundings),
            date_time_format: DateTimeFormat::new(&surroundings, &Settings::new()),
            mode_rules: ModeRules::from_mode(surroundings.mode.as_ref()),
            surroundings,
            instances: BTreeSet::new(),
            popup_seconds: 0.0,
            wants_announcements: true,
            streams: Vec::new(),
            server: Server::start(waker, TemporaryFolder::new("notification")),
            other_server: None,
            note_list: NoteList::read(&folder),
            popup_queue: PopupQueue::default(),
            is_quiet: file::read(&quiet_file),
            quiet_file,
            reply_field: None,
            open_places: Vec::new(),
            shown_groups: BTreeSet::new(),
            announced_texts: BTreeMap::new(),
            asked_notes: BTreeMap::new(),
            question_count: 0,
            sent_views: SentViews::default(),
        };
        pill.read_settings(&instances);
        pill.send_hello(bar)?;
        Ok(pill)
    }

    fn handle_message(&mut self, bar: &Bar, message: ToPill) -> io::Result<()> {
        match message {
            ToPill::Settings { instances } => self.read_settings(&instances),
            ToPill::Surroundings { surroundings } if surroundings != self.surroundings => {
                self.texts = load_texts(&surroundings);
                let old_surroundings = std::mem::replace(&mut self.surroundings, surroundings);
                self.date_time_format = DateTimeFormat::new(&self.surroundings, &Settings::new());
                self.send_hello(bar)?;
                if old_surroundings.mode != self.surroundings.mode {
                    self.mode_rules = ModeRules::from_mode(self.surroundings.mode.as_ref());
                    self.release_held_notes(
                        bar,
                        &old_surroundings.mode.map(|mode| mode.name).unwrap_or_default(),
                    )?;
                }
            }
            ToPill::Opened { place, .. } => {
                if !self.open_places.contains(&place) {
                    self.open_places.push(place);
                }
                self.note_list.set_frozen(true);
            }
            ToPill::Closed { place, .. } => {
                self.open_places.retain(|open_place| *open_place != place);
                if self.open_places.is_empty() {
                    self.note_list.set_frozen(false);
                    self.reply_field.take_if(|(_, note_place)| *note_place == NotePlace::List);
                }
            }
            ToPill::Click { button: PointerButton::Middle, .. } => self.set_quiet(!self.is_quiet),
            ToPill::PopupGone { id, .. } => {
                if let Ok(id) = id.parse() {
                    self.remove_popup(id);
                }
            }
            ToPill::Action { place, action, value } => {
                // The bar has already changed the chip that was clicked, so the card is sent again.
                self.sent_views.forget_part(Part::Peek);
                self.handle_action(bar, place, &action, value)?;
            }
            ToPill::Key { action, at: Some(element_id), .. } if action == "notification.dismiss" => {
                note_id_of_element(&element_id).into_iter().for_each(|id| self.dismiss(id, CLOSED_BY_USER));
            }
            ToPill::Key { action, at: Some(element_id), .. } if action == "notification.link" => {
                let note = note_id_of_element(&element_id).and_then(|id| self.note_list.get(id));
                let link = note.and_then(|note| note.pieces.iter().find_map(|piece| piece.link.as_ref()));
                link.into_iter().for_each(|address| web::open_in_browser(address));
            }
            ToPill::Answer { request, answer, last, .. } => {
                let note_id = if last {
                    self.asked_notes.remove(&request)
                } else {
                    self.asked_notes.get(&request).copied()
                };
                if answer == true {
                    note_id.into_iter().for_each(|id| self.note_list.mark_as_shown_by_other_pill(id));
                }
            }
            ToPill::Forget => {
                self.note_list.forget_saved();
                let note_ids: Vec<_> = self
                    .note_list
                    .visible_notes()
                    .filter(|note| !note.live.is_resident)
                    .map(|note| note.id)
                    .collect();
                note_ids.into_iter().for_each(|id| self.dismiss(id, CLOSED_BY_USER));
            }
            ToPill::Call { request, command, args } => {
                let (is_ok, answer) = self.run_command(bar, &command, args.first().map(String::as_str))?;
                bar.reply(request, is_ok, answer)?;
            }
            ToPill::Parcel { request, parcel: Parcel { kind, data, .. }, .. } => {
                let is_on = match data.trim() {
                    "on" if kind == DO_NOT_DISTURB_TYPE => Some(true),
                    "off" if kind == DO_NOT_DISTURB_TYPE => Some(false),
                    _ => None,
                };
                is_on.into_iter().for_each(|is_on| self.set_quiet(is_on));
                let info = is_on.map(|_| self.texts.t("do_not_disturb", &[]));
                let problem = if is_on.is_none() { "on, off".into() } else { String::new() };
                bar.send(&FromPill::Receipt { request, info, why: problem })?;
            }
            _ => {}
        }
        Ok(())
    }

    fn update(&mut self, bar: &Bar) -> io::Result<()> {
        for event in self.server.take_events() {
            self.handle_event(bar, event)?;
        }
        self.show(bar)
    }

    /// The card and the popups say how old a notification is, so they are updated every minute while they are
    /// shown.
    fn next_wake(&self) -> Option<i64> {
        let is_anything_shown = !self.open_places.is_empty() || !self.shown_groups.is_empty();
        is_anything_shown.then(|| now() / 60_000 * 60_000 + 60_000)
    }
}

impl Pill {
    fn send_hello(&self, bar: &Bar) -> io::Result<()> {
        let receiver = Receiver {
            id: RECEIVER_ID.into(),
            types: vec![DO_NOT_DISTURB_TYPE.into()],
            questions: Vec::new(),
            label: self.texts.t("do_not_disturb", &[]),
            icon: "bellOff".into(),
            shows: false,
        };
        bar.send_hello(&["toggle", "dnd", "setDnd", "dndState", "clear", "open", "reply"], vec![receiver])
    }

    fn read_settings(&mut self, instances: &BTreeMap<String, Settings>) {
        self.instances = instances.keys().cloned().collect();
        self.sent_views.retain_instances(instances);
        // There is only one notification server, so the first entry's settings are used.
        if let Some(settings) = instances.values().next() {
            self.popup_seconds = number_setting(settings, "popupSeconds", 1..=3_600) as f64;
            self.wants_announcements = is_not_turned_off(settings, "announce");
            self.streams = streams::read_streams(settings);
            self.date_time_format = DateTimeFormat::new(&self.surroundings, settings);
        }
    }

    fn run_command(
        &mut self,
        bar: &Bar,
        command: &str,
        argument: Option<&str>,
    ) -> io::Result<(bool, String)> {
        match command {
            "toggle" => {
                bar.toggle_card(self.open_places.first(), self.instances.first())?;
            }
            "dnd" => self.set_quiet(!self.is_quiet),
            "setDnd" => match argument {
                Some("true" | "on") => self.set_quiet(true),
                Some("false" | "off") => self.set_quiet(false),
                _ => return Ok((false, "setDnd true|false".into())),
            },
            "dndState" => {}
            "clear" => self.clear_notes(),
            "open" => {
                let newest_id = self.reachable_notes().next().map(|note| note.id);
                newest_id.into_iter().for_each(|id| self.activate(id));
            }
            "reply" => {
                let answerable_note = self
                    .reachable_notes()
                    .find(|note| note.live.reply_placeholder.is_some() || note.needs_paste());
                if let Some(id) = answerable_note.map(|note| note.id) {
                    let instance = self.instances.first().cloned().unwrap_or_default();
                    let note_place =
                        if self.popup_queue.is_shown(id) { NotePlace::Popup } else { NotePlace::List };
                    self.open_reply_field(bar, id, note_place, Place::for_instance(instance))?;
                }
            }
            _ => return Ok((false, format!("no \"{command}\""))),
        }
        let is_state_command = matches!(command, "dnd" | "setDnd" | "dndState");
        Ok((
            true,
            if is_state_command { if self.is_quiet { "on" } else { "off" }.into() } else { String::new() },
        ))
    }

    /// Returns the notifications that a command can be about, with the newest first.
    fn reachable_notes(&self) -> impl Iterator<Item = &note::Note> {
        self.note_list.reachable_notes(|id| self.popup_queue.is_shown(id))
    }

    fn handle_event(&mut self, bar: &Bar, event: Event) -> io::Result<()> {
        match event {
            Event::OtherServer(server_name) => self.other_server = server_name,
            Event::NoteClosed(id) => self.dismiss(id, CLOSED_BY_APP),
            Event::NoteReceived(note) => {
                let (id, can_pop_up) = (note.id, !self.is_quiet || note.is_critical());
                let announcement = self.view_builder().announcement(&note);
                let (is_transient, stream_name) =
                    (note.live.is_transient, streams::find_stream_name(&self.streams, &note));
                let is_new = self.note_list.get(id).is_none();
                // Other pills are told who the notification is from and the name of its app, but not what it
                // says.
                let data = json!({ "entry": note.entry, "app": note.app, "title": note.title });
                if self.note_list.add(*note).is_some() {
                    return Ok(());
                }
                self.question_count += 1;
                self.asked_notes.insert(self.question_count, id);
                bar.send(&FromPill::Ask {
                    request: self.question_count,
                    question: NOTICE_QUESTION.into(),
                    data,
                })?;
                let held_part = self
                    .note_list
                    .get(id)
                    .map(|note| self.mode_rules.held_part(note, &stream_name))
                    .unwrap_or_default();
                if held_part != HeldPart::Nothing {
                    self.note_list.set_held_part(id, held_part);
                    return Ok(());
                }
                if can_pop_up && let Some(note) = self.note_list.get(id) {
                    self.popup_queue.add(note, stream_name);
                    if is_new
                        && self.wants_announcements
                        && let Some(place) = self.open_places.first().cloned()
                    {
                        self.announced_texts.insert(id, announcement.clone());
                        bar.send(&FromPill::Announce { place, text: announcement })?;
                    }
                } else if is_transient {
                    self.dismiss(id, CLOSED_BY_TIME);
                }
            }
        }
        Ok(())
    }

    /// Shows what the last mode kept back, because it has ended or another has begun. The newest
    /// notifications become popups.
    fn release_held_notes(&mut self, bar: &Bar, mode_name: &str) -> io::Result<()> {
        let held_ids = self.note_list.release_held_notes();
        if held_ids.is_empty() {
            return Ok(());
        }
        let text_values = [("count", held_ids.len().into()), ("mode", mode_name.into())];
        let text = self.texts.t("notifications_came_during", &text_values);
        for place in self
            .instances
            .iter()
            .filter(|_| self.wants_announcements)
            .map(|instance| Place::for_instance(instance.clone()))
        {
            bar.send(&FromPill::Announce { place, text: text.clone() })?;
        }
        let mut popup_notes: Vec<(i64, String)> = Vec::new();
        for id in held_ids.into_iter().filter(|_| !self.is_quiet) {
            let Some(note) = self.note_list.get(id).filter(|_| !self.popup_queue.is_shown(id)) else {
                continue;
            };
            let stream_name = streams::find_stream_name(&self.streams, note);
            let taken_count =
                popup_notes.iter().filter(|(_, other_stream)| *other_stream == stream_name).count();
            if taken_count < self.popup_queue.free_places(&stream_name) {
                popup_notes.push((id, stream_name));
            } else {
                self.popup_queue.keep_in_bell(note, stream_name);
            }
        }
        for (id, stream_name) in popup_notes.into_iter().rev() {
            if let Some(note) = self.note_list.get(id) {
                self.popup_queue.add(note, stream_name);
            }
        }
        Ok(())
    }

    fn handle_action(
        &mut self,
        bar: &Bar,
        place: Place,
        action: &str,
        value: Option<ElementValue>,
    ) -> io::Result<()> {
        let mut parts = action.split(':');
        let (action_name, id) =
            (parts.next().unwrap_or_default(), parts.next().and_then(|id| id.parse().ok()));
        let index = parts.next().and_then(|text| text.parse::<usize>().ok());
        match (action_name, id) {
            ("dnd", _) => self.set_quiet(!self.is_quiet),
            ("clear", _) => {
                self.clear_notes();
                // The rows stay in the open card, so it doesn't say that there are none.
                if self.note_list.visible_notes().next().is_none() {
                    self.show(bar)?;
                    let text = self.texts.t("no_notifications", &[]);
                    bar.send(&FromPill::Announce { place, text })?;
                }
            }
            ("more", _) => bar.open_card(place, Part::Full)?,
            ("cancel", _) => self.reply_field = None,
            ("open", Some(id)) => self.activate(id),
            ("dismiss", Some(id)) => self.dismiss(id, CLOSED_BY_USER),
            ("reply", Some(id)) => self.open_reply_field(bar, id, NotePlace::List, place)?,
            ("answer", Some(id)) => self.open_reply_field(bar, id, NotePlace::Popup, place)?,
            ("send", Some(id)) => {
                if let Some(ElementValue::Text(text)) = value {
                    self.send_reply(id, text);
                }
            }
            ("use", Some(id)) => {
                let button_action = self.note_list.get(id).and_then(|note| note.live.actions.get(index?));
                if let Some((name, _)) = button_action.cloned() {
                    self.server.send_message(AppMessage::Action(id, name));
                    self.handle_used(id);
                }
            }
            ("link", Some(id)) => {
                let link = self.note_list.get(id).and_then(|note| note.pieces.get(index?)?.link.as_ref());
                link.into_iter().for_each(|address| web::open_in_browser(address));
            }
            _ => {}
        }
        Ok(())
    }

    /// Opens what the notification is about. Its app is told that it was clicked, and the app's window gets
    /// the focus.
    fn activate(&mut self, id: i64) {
        let Some(note) = self.note_list.get(id) else { return };
        if note.has_default_action() {
            self.server.send_message(AppMessage::Action(id, "default".into()));
        }
        window::focus_window(note);
        self.handle_used(id);
    }

    /// Shows a field where the user can write an answer. If it is in the list, the full card opens and stays
    /// open.
    fn open_reply_field(
        &mut self,
        bar: &Bar,
        id: i64,
        note_place: NotePlace,
        place: Place,
    ) -> io::Result<()> {
        self.reply_field = Some((id, note_place));
        self.show(bar)?;
        if note_place == NotePlace::List { bar.open_card(place, Part::Full) } else { Ok(()) }
    }

    fn send_reply(&mut self, id: i64, text: String) {
        let Some(note) = self.note_list.get(id).filter(|_| !text.trim().is_empty()) else { return };
        if note.live.reply_placeholder.is_some() {
            self.server.send_message(AppMessage::Reply(id, note.live.sender_bus_name.clone(), text));
        } else {
            self.server.send_message(AppMessage::Action(id, "default".into()));
            window::paste_reply(note, text);
        }
        self.reply_field = None;
        self.handle_used(id);
    }

    /// Called when the user has used a notification. It is removed, unless its app wants it to stay. In that
    /// case only the popup is removed.
    fn handle_used(&mut self, id: i64) {
        if self.note_list.get(id).is_some_and(|note| note.live.is_resident) {
            self.popup_queue.remove(id);
        } else {
            self.dismiss(id, CLOSED_BY_USER);
        }
    }

    fn dismiss(&mut self, id: i64, reason: u32) {
        self.popup_queue.remove(id);
        self.reply_field.take_if(|(reply_id, _)| *reply_id == id);
        self.announced_texts.remove(&id);
        for note in self.note_list.remove(id) {
            // A notification from before a restart has no app that can be told.
            if note.id > 0 {
                self.server.send_message(AppMessage::Closed(note.id, reason));
            }
        }
    }

    /// Removes the popup of a notification. If the notification shouldn't be kept after that, it is removed
    /// too.
    fn remove_popup(&mut self, id: i64) {
        if self.popup_queue.remove(id) && self.note_list.get(id).is_some_and(|note| note.live.is_transient) {
            self.dismiss(id, CLOSED_BY_TIME);
        }
    }

    fn remove_all_popups(&mut self) {
        self.popup_queue.clear();
        let transient_ids: Vec<_> = self
            .note_list
            .visible_notes()
            .filter(|note| note.live.is_transient)
            .map(|note| note.id)
            .collect();
        transient_ids.into_iter().for_each(|id| self.dismiss(id, CLOSED_BY_TIME));
    }

    /// Removes all notifications, except those that their apps want to stay.
    fn clear_notes(&mut self) {
        self.popup_queue.clear();
        let note_ids: Vec<_> = self
            .note_list
            .visible_notes()
            .filter(|note| !note.live.is_resident)
            .map(|note| note.id)
            .collect();
        note_ids.into_iter().for_each(|id| self.dismiss(id, CLOSED_BY_USER));
    }

    fn set_quiet(&mut self, is_quiet: bool) {
        self.is_quiet = is_quiet;
        file::save(&self.quiet_file, &is_quiet);
        if is_quiet {
            self.remove_all_popups();
        }
    }

    fn view_builder(&self) -> ViewBuilder<'_> {
        ViewBuilder { texts: &self.texts, date_time_format: &self.date_time_format }
    }

    fn show(&mut self, bar: &Bar) -> io::Result<()> {
        let view_builder = self.view_builder();
        let bell_state = BellState {
            note_count: self.note_list.visible_notes().count(),
            held_count: self.note_list.held_count(),
            is_quiet: self.is_quiet,
            other_server: self.other_server.as_deref(),
        };
        let reply_id_in = |note_place| {
            self.reply_field.filter(|(_, field_place)| *field_place == note_place).map(|(id, _)| id)
        };
        let (tab, card) = (
            view_builder.tab(&bell_state),
            view_builder.card(&bell_state, &self.note_list.card_notes(), reply_id_in(NotePlace::List)),
        );
        for instance in &self.instances {
            let views = [(Part::Tab, tab.clone()), (Part::Peek, card.clone())];
            self.sent_views.show(bar, &Place::for_instance(instance.clone()), views)?;
        }
        let view_builder = self.view_builder();
        let Some(first_instance) = self.instances.first() else { return Ok(()) };
        let mut shown_groups = BTreeSet::new();
        for stream in &self.streams {
            let build_popup = |id: i64| {
                let note = self.note_list.get(id)?;
                let is_answering = reply_id_in(NotePlace::Popup) == Some(id);
                let is_staying = note.is_critical() || is_answering;
                let view = view_builder.popup(note, is_answering);
                let is_announced = self.announced_texts.get(&id) == Some(&view.name);
                Some(Popup {
                    id: id.to_string(),
                    view,
                    seconds: (!is_staying).then_some(self.popup_seconds),
                    urgent: note.is_critical(),
                    silent: !self.wants_announcements || is_announced,
                })
            };
            let popups: Vec<_> = self.popup_queue.shown_ids(&stream.name).filter_map(build_popup).collect();
            // If the group was already empty, there is nothing to tell the bar.
            if popups.is_empty() && !self.shown_groups.contains(&stream.name) {
                continue;
            }
            if !popups.is_empty() {
                shown_groups.insert(stream.name.clone());
            }
            bar.send(&FromPill::Popups {
                place: Place::for_instance(first_instance.clone()),
                group: stream.name.clone(),
                spot: stream.spot.clone(),
                over: stream.is_over_fullscreen,
                captured: stream.is_captured,
                popups,
                more: view_builder.more_button(self.popup_queue.hidden_count(&stream.name)),
            })?;
        }
        self.shown_groups = shown_groups;
        Ok(())
    }
}
