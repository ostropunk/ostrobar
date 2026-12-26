//! What the pill shows. The tab has a camera, or what is being captured now. The card has everything that can
//! be captured, and the choices for it.

use crate::recorder::Sound;
use ostrobar_pill::{
    Texts,
    captures::{CaptureSummary, PASSWORD_PROMPTS_NAME, Visibility},
    elements::{
        bold_text, button, capitalize, chip, column, glyph, line, send_to_line, small_wrapped_text, text,
        toggle,
    },
    texts::padded_minutes_and_seconds,
};
use ostrobar_protocol::{
    look::{Align, CardWidth, Color, TextSize},
    message::Receiver,
    node::{Kind, Node},
    view::{Style, View},
};
use std::path::Path;

/// The shape of the last screenshot in the card: its width divided by its height.
const PICTURE_RATIO: f32 = 3.0;
/// The countdowns that can be chosen in the card, in seconds. In config.json it can be
/// any number up to 60.
const COUNTDOWN_CHOICES: [i64; 4] = [0, 3, 5, 10];

/// The service that the user streams to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Service {
    Twitch,
    YouTube,
    Other,
}

pub const SERVICES: [Service; 3] = [Service::Twitch, Service::YouTube, Service::Other];

impl Service {
    pub fn name(self) -> &'static str {
        match self {
            Self::Twitch => "Twitch",
            Self::YouTube => "YouTube",
            Self::Other => "RTMP",
        }
    }

    /// The part of the address that comes before the stream key.
    pub fn address_prefix(self) -> &'static str {
        match self {
            Self::Twitch => "rtmp://live.twitch.tv/app/",
            Self::YouTube => "rtmp://a.rtmp.youtube.com/live2/",
            Self::Other => "",
        }
    }
}

pub struct ViewData<'a> {
    pub texts: &'a Texts,
    /// Seconds left until the recording starts. None if there is no countdown.
    pub countdown_seconds_left: Option<i64>,
    /// How long the recording has been going, in seconds. None if there is no recording.
    pub recorded_seconds: Option<i64>,
    /// How long the stream has been going, in seconds. None if there is no stream.
    pub streamed_seconds: Option<i64>,
    pub is_replay_on: bool,
    /// Another app is capturing the screen.
    pub is_screen_shared: bool,
    pub sound: Sound,
    /// Recordings are of the whole screen. If false, the user draws an area.
    pub is_whole_screen: bool,
    pub countdown_seconds: i64,
    pub replay_seconds: i64,
    /// The stream has an address, so it can be started.
    pub can_stream: bool,
    /// The service whose address the user is being asked for. None if the card doesn't ask.
    pub asked_service: Option<Service>,
    /// The key of a message about the stream's address.
    pub stream_message_key: Option<&'a str>,
    /// What captures show. None if the bar hasn't told yet.
    pub captures: Option<&'a CaptureSummary>,
    /// Whether something on the screen is hidden in captures, also by another program.
    pub hides_something: bool,
    /// Something is being recorded or streamed straight from the screen, with everything that is hidden.
    pub shows_everything_now: bool,
    pub last_screenshot: Option<&'a Path>,
    pub receivers: &'a [Receiver],
}

impl ViewData<'_> {
    fn t(&self, key: &str) -> String {
        self.texts.t(key, &[])
    }

    pub fn tab(&self) -> View {
        let is_shared = self.is_screen_shared && self.recorded_seconds.is_none();
        let (icon, color) = match () {
            () if self.recorded_seconds.is_some() => ("record", "error"),
            () if is_shared => ("record", "warning"),
            () => ("camera", "text"),
        };
        let breathes = self.recorded_seconds.is_some();
        let color = Some(Color::theme(color));
        let mut parts = vec![Kind::Glyph { icon: icon.into(), size: TextSize::Body, color, breathes }.into()];
        let mut spoken_parts = Vec::new();
        if is_shared {
            spoken_parts.push(self.t("the_screen_is_being_recorded_or"));
        }
        // A screen reader doesn't say the times, because it would start again every second.
        let mut add_time = |shown_text: String, text_key: &str| {
            parts.push(text(shown_text, TextSize::Body, "error"));
            spoken_parts.push(self.t(text_key));
        };
        if let Some(seconds_left) = self.countdown_seconds_left {
            add_time(seconds_left.to_string(), "recording_starts_soon");
        } else if let Some(time) = self.recorded_seconds.map(padded_minutes_and_seconds) {
            add_time(time, "recording");
        }
        if let Some(time) = self.streamed_seconds.map(padded_minutes_and_seconds) {
            add_time(format!("{} {time}", self.t("live_in_the_bar")), "live");
        }
        if self.is_replay_on {
            parts.push(glyph("replay", TextSize::Body, "accent"));
            spoken_parts.push(self.t("replay_buffer_on"));
        }
        if self.has_only_chosen_apps() {
            parts.push(glyph("filter", TextSize::Body, "accent"));
            spoken_parts.push(self.t("others_see_only_chosen_apps"));
        }
        // Stop is a button of its own. A click anywhere else on the tab opens the card as usual.
        if self.recorded_seconds.is_some() || self.countdown_seconds_left.is_some() {
            let stop_icon = glyph("stop", TextSize::Body, "error");
            let stop_button =
                Kind::Press { action: "stopRecording".into(), aside: None, child: Box::new(stop_icon) };
            parts.push(Node::from(stop_button).spoken(self.t("stop")));
        }
        let mut root = line(1.5, parts);
        if !spoken_parts.is_empty() {
            root = root.spoken(spoken_parts.join(", "));
        }
        View { root, title: self.t("screen_capture"), width: CardWidth::S, style: Style::Card, focus: None }
    }

    pub fn card(&self) -> View {
        let mut nodes = Vec::new();
        let hidden_names = self.hidden_names();
        if self.shows_everything_now && !hidden_names.is_empty() {
            nodes.push(
                small_wrapped_text(self.t("what_is_running_shows_everything"), "warning")
                    .id("showsEverything"),
            );
        }
        if let Some(captures) = self.captures.filter(|captures| captures.has_only_chosen_apps) {
            nodes.push(small_wrapped_text(self.what_others_see(captures), "textSoft").id("onlyShown"));
        } else if !hidden_names.is_empty() {
            let values = [("names", hidden_names.join(", ").into())];
            nodes.push(
                small_wrapped_text(self.texts.t("hidden_in_captures", &values), "textSoft").id("hidden"),
            );
        }
        if self.is_screen_shared && self.recorded_seconds.is_none() {
            nodes.push(small_wrapped_text(self.t("screen_is_shared_warning"), "warning").id("shared"));
        }
        nodes.push(self.titled_part("screenshot", self.screenshot_part()));
        nodes.push(self.titled_part("recording", self.recording_part()));
        nodes.push(self.titled_part("replay", self.replay_part()));
        nodes.push(self.titled_part("live", self.stream_part()));
        nodes.push(self.titled_part("captures", self.captures_part()));
        if let Some(screenshot) = self.last_screenshot {
            let picture =
                Kind::Picture { path: screenshot.to_string_lossy().into(), ratio: Some(PICTURE_RATIO) };
            let picture_button =
                Kind::Press { action: "last".into(), aside: None, child: Box::new(picture.into()) };
            nodes.push(Node::from(picture_button).id("last").spoken(self.t("open_the_last_screenshot")));
            if !self.receivers.is_empty() {
                nodes.push(send_to_line(self.t("send_to"), "send", self.receivers));
            }
        }
        let focus = self.asked_service.map(|_| "address".into());
        let root = column(3.0, nodes);
        let root = if self.asked_service.is_some() { root.on_escape("cancel") } else { root };
        View { root, title: self.t("capture"), width: CardWidth::S, style: Style::Card, focus }
    }

    fn has_only_chosen_apps(&self) -> bool {
        self.captures.is_some_and(|captures| captures.has_only_chosen_apps)
    }

    /// Says which apps others see when they see only chosen apps.
    fn what_others_see(&self, captures: &CaptureSummary) -> String {
        let chosen_apps = captures.choosable_apps().filter(|app| app.is_chosen);
        let titles: Vec<_> = chosen_apps.map(|app| app.title.as_str()).collect();
        if titles.is_empty() {
            return self.t("others_see_only_the_wallpaper");
        }
        self.texts.t("others_see_only", &[("names", titles.join(", ").into())])
    }

    /// Returns the switches for what captures show.
    fn captures_part(&self) -> Vec<Node> {
        let mut nodes = Vec::new();
        if let Some(captures) = self.captures
            && captures.has_switch_for_chosen_apps()
        {
            let label = self.t("only_chosen_apps_in_captures");
            nodes.push(toggle(label, captures.has_only_chosen_apps, "onlyChosenApps"));
            if captures.has_only_chosen_apps {
                nodes.extend(captures.choosable_apps().map(|app| {
                    let label = self.texts.t("show_name", &[("name", app.title.as_str().into())]);
                    toggle(label, app.is_chosen, format!("chosenApp:{}", app.name))
                }));
                return nodes;
            }
        }
        let hidden_titles = self.captures.map(CaptureSummary::titles_that_hide_bar).unwrap_or_default();
        let is_hidden = |visibility_of: fn(&CaptureSummary) -> Visibility| {
            self.captures.is_some_and(|captures| visibility_of(captures) != Visibility::Shown)
        };
        nodes.push(if hidden_titles.is_empty() {
            toggle(self.t("no_bar_in_captures"), is_hidden(|captures| captures.bar), "withoutBar")
        } else {
            let names = hidden_titles.join(", ").into();
            let reason = self.texts.t("a_hidden_pill_hides_the_bar", &[("names", names)]);
            small_wrapped_text(reason, "textSoft").id("barIsLocked")
        });
        let popups_label = self.t("no_notifications_in_captures");
        nodes.push(toggle(popups_label, is_hidden(|captures| captures.popups), "withoutPopups"));
        nodes.push(small_wrapped_text(self.t("choose_pills_and_apps_in_settings"), "textFaint"));
        nodes
    }

    /// Returns the names of everything that others don't see.
    fn hidden_names(&self) -> Vec<String> {
        let Some(captures) = self.captures else { return Vec::new() };
        let mut names = Vec::new();
        if captures.bar != Visibility::Shown {
            names.push(self.t("the_bar"));
        }
        if captures.popups != Visibility::Shown {
            names.push(self.t("the_notifications"));
        }
        for part in captures.pills.iter().chain(&captures.apps) {
            let is_prompts = part.name == PASSWORD_PROMPTS_NAME;
            let title =
                if is_prompts { self.t("windows_that_ask_for_a_password") } else { part.title.clone() };
            match part.visibility {
                Visibility::Shown => {}
                Visibility::LeftOut => names.push(title),
                Visibility::BlackBox => {
                    names.push(self.texts.t("black_box_name", &[("name", title.into())]));
                }
            }
        }
        names
    }

    fn titled_part(&self, heading: &str, mut children: Vec<Node>) -> Node {
        children.insert(0, Kind::Heading { text: self.t(heading) }.into());
        column(1.5, children).id(format!("part:{heading}"))
    }

    /// Returns buttons in a row. A screen reader says what each button is about before its label, as in
    /// "Recording: Area".
    fn choice_buttons(&self, part: &str, choices: &[(&str, &str, &str)]) -> Node {
        let choice_button = |(label, icon, action): &(&str, &str, &str)| {
            button(self.t(label), icon, action.to_owned())
                .id(action.to_owned())
                .spoken(self.spoken_label(part, label))
        };
        let children = choices.iter().map(choice_button).collect();
        Kind::Line { gap: 1.5, align: Align::Center, wrap: true, children }.into()
    }

    /// Returns what a screen reader says for a button or a choice in one of the parts, such as
    /// "Recording: Stop".
    fn spoken_label(&self, part: &str, label: &str) -> String {
        format!("{}: {}", self.t(part), self.t(label))
    }

    fn screenshot_part(&self) -> Vec<Node> {
        let choices = [
            ("area", "area", "screenshot:area"),
            ("window", "window", "screenshot:window"),
            ("screen", "monitor", "screenshot:screen"),
        ];
        vec![self.choice_buttons("screenshot", &choices)]
    }

    fn recording_part(&self) -> Vec<Node> {
        if let Some(time) = self.recorded_seconds.map(padded_minutes_and_seconds) {
            let stop_button =
                button(format!("{} · {time}", self.t("stop")), "stop", "stopRecording").id("stop");
            let stop_button = stop_button.spoken(self.spoken_label("recording", "stop"));
            return vec![line(1.0, vec![stop_button])];
        }
        let sound_choices = [
            (Sound::None, "no_sound", "sound:none"),
            (Sound::Desktop, "desktop_sound", "sound:desktop"),
            (Sound::Both, "microphone", "sound:both"),
        ];
        let sound_chips = sound_choices.map(|(sound, label, action)| {
            let spoken_key = if sound == Sound::Both { "sound_and_microphone" } else { label };
            chip(self.t(label), self.sound == sound, action).spoken(self.t(spoken_key))
        });
        let countdown_chips = COUNTDOWN_CHOICES.map(|countdown| {
            let values = [("seconds", (countdown as f64).into())];
            let (label, spoken) = match countdown {
                0 => (self.t("no_count_in"), self.t("no_count_in")),
                _ => (self.texts.t("count_s", &values), self.texts.t("s_count_in", &values)),
            };
            chip(label, self.countdown_seconds == countdown, format!("countdownSeconds:{countdown}"))
                .spoken(spoken)
        });
        let chip_row = |children| Kind::Line { gap: 1.0, align: Align::Center, wrap: true, children }.into();
        let hides_something = self.hides_something;
        let target_chips =
            [("area", "area", false), ("screen", "monitor", true)].map(|(label, icon, is_whole_screen)| {
                let action = format!("target:{label}");
                let (is_chosen, spoken) =
                    (self.is_whole_screen == is_whole_screen, self.spoken_label("recording", label));
                let chip = Kind::Chip {
                    plain: false,
                    label: self.t(label),
                    icon: icon.into(),
                    on: is_chosen,
                    action: action.clone(),
                };
                Node::from(chip).id(action).spoken(spoken)
            });
        // The button that starts the recording is red and has a dot, to set it apart from the choices above
        // it.
        let dot = glyph("record", TextSize::Body, "textOnAccent");
        let label = line(1.0, vec![dot, bold_text(self.t("record"), TextSize::Body, "textOnAccent")]);
        let frame = Kind::Frame { color: Some(Color::theme("error")), padding: 1.0, child: Box::new(label) };
        let record_button =
            Kind::Press { action: "record".into(), aside: None, child: Box::new(frame.into()) };
        let target_node = if hides_something {
            small_wrapped_text(self.t("an_area_would_show_what_is_hidden"), "textSoft").id("noArea")
        } else {
            chip_row(target_chips.into())
        };
        vec![
            target_node,
            chip_row(sound_chips.into()),
            chip_row(countdown_chips.into()),
            line(1.5, vec![Node::from(record_button).id("record").spoken(self.t("record"))]),
            small_wrapped_text(capitalize(&self.t("stop_it_with_on_the_pill")), "textFaint"),
        ]
    }

    fn replay_part(&self) -> Vec<Node> {
        let count = [("count", (self.replay_seconds as f64).into())];
        let toggle_key = if self.is_replay_on { "turn_off" } else { "turn_on" };
        let toggle_button =
            button(self.t(toggle_key), "replay", "replay").spoken(self.spoken_label("replay", toggle_key));
        let mut buttons = vec![toggle_button.id("replay")];
        if self.is_replay_on {
            let spoken = self.texts.t("save_the_last_seconds", &count);
            let values = [("replay_seconds", (self.replay_seconds as f64).into())];
            buttons.push(
                button(self.texts.t("save_s", &values), "download", "saveReplay").id("save").spoken(spoken),
            );
        }
        let description = capitalize(&self.texts.t("the_last_seconds_of_the_screen", &count));
        vec![line(1.5, buttons), small_wrapped_text(description, "textFaint")]
    }

    fn stream_part(&self) -> Vec<Node> {
        let mut nodes = Vec::new();
        if let Some(service) = self.asked_service {
            let service_chips = SERVICES
                .map(|choice| chip(choice.name(), choice == service, format!("service:{}", choice.name())));
            nodes.push(line(1.0, service_chips.into()));
            let (help_key, label) = match service {
                Service::Twitch => {
                    ("twitch_creator_dashboard_settings_stream_the", "the_stream_key_not_shown")
                }
                Service::YouTube => ("youtube_studio_go_live_stream_the", "the_stream_key_not_shown"),
                Service::Other => ("the_whole_address_rtmp_or_rtmps", "the_address_not_shown"),
            };
            nodes.push(small_wrapped_text(self.t(help_key), "textSoft"));
            let label = self.t(label).trim().trim_end_matches(':').to_owned();
            let field = Kind::SecretField { label, placeholder: String::new(), action: "address".into() };
            nodes.push(Node::from(field).id("address"));
        } else {
            let mut buttons = Vec::new();
            if let Some(time) = self.streamed_seconds.map(padded_minutes_and_seconds) {
                let end_text = self.t("end_the_stream");
                buttons.push(
                    button(format!("{end_text} · {time}"), "stop", "stream").id("stream").spoken(end_text),
                );
            } else if self.can_stream {
                buttons.push(button(self.t("go_live"), "record", "stream").id("stream"));
            }
            if self.streamed_seconds.is_none() {
                let label = if self.can_stream { "change_the_stream_key" } else { "set_up_streaming_now" };
                let label = self.t(label).trim_end_matches('?').to_owned();
                buttons.push(button(label, "settings", "setUp").id("setUp"));
            }
            nodes.push(line(1.5, buttons));
            if self.can_stream {
                nodes.push(small_wrapped_text(
                    capitalize(&self.t("the_screen_and_the_sound_chosen")),
                    "textFaint",
                ));
            }
        }
        nodes.extend(self.stream_message_key.map(|message_key| {
            bold_text(self.t(message_key), TextSize::Small, "textSoft").id("said").announce()
        }));
        nodes
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ostrobar_pill::load_texts;
    use ostrobar_protocol::{check, message::Surroundings};
    use serde_json::json;

    #[test]
    fn the_times_are_shown_but_not_said() {
        let texts = load_texts(&Surroundings { language: "en".into(), ..Surroundings::default() });
        let view_data = |seconds| ViewData {
            texts: &texts,
            countdown_seconds_left: None,
            recorded_seconds: Some(seconds),
            streamed_seconds: Some(seconds),
            is_replay_on: true,
            is_screen_shared: false,
            sound: Sound::Both,
            is_whole_screen: true,
            countdown_seconds: 0,
            replay_seconds: 30,
            can_stream: true,
            asked_service: None,
            stream_message_key: None,
            captures: None,
            hides_something: false,
            shows_everything_now: false,
            last_screenshot: None,
            receivers: &[],
        };
        let tab = view_data(7).tab();
        assert_eq!(tab.root.spoken.as_deref(), Some("Recording, Live, Replays are on"));
        assert_eq!(tab.root.spoken, view_data(8).tab().root.spoken);
        let card = view_data(7).card();
        assert_eq!(check::check_view(&card), check::Report::default());
        let spoken = |id: &str| card.root.find(id).and_then(|node| node.spoken.clone()).unwrap_or_default();
        assert_eq!(
            [spoken("stop"), spoken("stream"), spoken("replay"), spoken("save")],
            ["Recording: Stop", "End the live stream", "Replay: Turn off", "Save the last 30 seconds"]
        );
    }

    #[test]
    fn the_card_says_what_others_dont_see() {
        let texts = load_texts(&Surroundings { language: "en".into(), ..Surroundings::default() });
        let card = |captures: serde_json::Value, shows_everything_now, has_private_layer| {
            let captures: CaptureSummary = serde_json::from_value(captures).unwrap();
            let view_data = ViewData {
                texts: &texts,
                countdown_seconds_left: None,
                recorded_seconds: None,
                streamed_seconds: None,
                is_replay_on: false,
                is_screen_shared: false,
                sound: Sound::None,
                is_whole_screen: false,
                countdown_seconds: 0,
                replay_seconds: 30,
                can_stream: false,
                asked_service: None,
                stream_message_key: None,
                captures: Some(&captures),
                hides_something: captures.leaves_something_out || has_private_layer,
                shows_everything_now,
                last_screenshot: None,
                receivers: &[],
            };
            let card = view_data.card();
            assert_eq!(check::check_view(&card), check::Report::default());
            card.root
        };
        let text_of = |root: &Node, id: &str| match root.find(id).map(|node| node.kind.clone()) {
            Some(Kind::Text { text, .. }) => text,
            _ => String::new(),
        };
        let nothing_hidden = json!({ "bar": "shown", "popups": "shown", "leavesSomethingOut": false, "pills": [], "apps": [] });
        let root = card(nothing_hidden.clone(), true, false);
        assert!(root.find("target:area").is_some() && root.find("withoutBar").is_some());
        assert!(["hidden", "noArea", "showsEverything"].iter().all(|id| root.find(id).is_none()));

        let part = |name: &str, title: &str, visibility: &str| json!({ "name": name, "title": title, "visibility": visibility, "isSuggested": false });
        let some_hidden = json!({ "bar": "leftOut", "popups": "leftOut", "leavesSomethingOut": true,
            "pills": [part("clock", "Clock", "shown"), part("mail", "Mail", "leftOut")],
            "apps": [part("passwordPrompts", "", "leftOut"), part("a", "App", "blackBox")] });
        let root = card(some_hidden.clone(), false, false);
        assert_eq!(
            text_of(&root, "hidden"),
            "Hidden from others: the bar, notification popups, Mail, windows that ask for a password, App (black box)"
        );
        assert!(root.find("withoutBar").is_none(), "a hidden pill decides it");
        assert!(text_of(&root, "barIsLocked").contains("because you have hidden: Mail."));
        // Only chosen apps are shown, and one of them is hidden anyway.
        assert!(root.find("onlyChosenApps").is_none(), "it isn't offered without the plugin");
        let only_chosen = |is_chosen: bool| {
            let mut app = part("a", "App", "shown");
            app["isChosen"] = json!(is_chosen);
            let mut hidden_app = part("b", "Notes", "leftOut");
            hidden_app["isChosen"] = json!(true);
            json!({ "bar": "leftOut", "popups": "leftOut", "leavesSomethingOut": true, "pills": [],
                "apps": [part("passwordPrompts", "", "shown"), app, hidden_app], "hasOnlyChosenApps": true, "canHaveOnlyChosenApps": true })
        };
        let root_with_list = card(only_chosen(true), false, false);
        assert_eq!(text_of(&root_with_list, "onlyShown"), "Others see only your wallpaper and: App");
        assert!(root_with_list.find("chosenApp:a").is_some() && root_with_list.find("withoutBar").is_none());
        let not_offered = ["hidden", "chosenApp:b", "chosenApp:passwordPrompts", "target:area"];
        assert!(not_offered.iter().all(|id| root_with_list.find(id).is_none()));
        let root_without_apps = card(only_chosen(false), false, false);
        assert!(text_of(&root_without_apps, "onlyShown").starts_with("Others see only your wallpaper."));
        // Another program can have something on the screen that is never shown to others.
        let root_with_private_layer = card(nothing_hidden, false, true);
        assert!(root_with_private_layer.find("target:area").is_none());
        // The recorder reads an area straight from the screen.
        assert!(root.find("target:area").is_none() && root.find("noArea").is_some());
        assert!(root.find("showsEverything").is_none());
        assert!(card(some_hidden, true, false).find("showsEverything").is_some());
    }
}
