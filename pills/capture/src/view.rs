//! What the pill shows. The tab has a camera, or what is being captured now. The card has everything that can
//! be captured, and the choices for it.

use crate::recorder::Sound;
use ostrobar_pill::{
    Words,
    parts::{bold, button, capital, chip, column, glyph, line, send_to, small, text},
};
use ostrobar_protocol::{
    look::{Align, CardWidth, Color, TextSize},
    message::Receiver,
    node::{Kind, Node},
    view::{Style, View},
};
use std::path::Path;

/// The shape of the last screenshot in the card: its width divided by its height.
const RATIO: f32 = 3.0;
/// The countdowns that can be chosen in the card, in seconds. In config.json it can be
/// any number up to 60.
const COUNTS: [i64; 4] = [0, 3, 5, 10];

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
    pub fn address(self) -> &'static str {
        match self {
            Self::Twitch => "rtmp://live.twitch.tv/app/",
            Self::YouTube => "rtmp://a.rtmp.youtube.com/live2/",
            Self::Other => "",
        }
    }
}

pub struct Shown<'a> {
    pub words: &'a Words,
    /// Seconds left until the recording starts. None if there is no countdown.
    pub counting: Option<i64>,
    /// How long the recording has been going, in seconds. None if there is no recording.
    pub recording: Option<i64>,
    /// How long the stream has been going, in seconds. None if there is no stream.
    pub streaming: Option<i64>,
    pub replaying: bool,
    /// Another app is capturing the screen.
    pub shared: bool,
    pub sound: Sound,
    /// Recordings are of the whole screen. If false, the user draws an area.
    pub screen: bool,
    pub count_in: i64,
    pub replay_seconds: i64,
    /// The stream has an address, so it can be started.
    pub can_stream: bool,
    /// The service whose address the user is being asked for. None if the card doesn't ask.
    pub asks: Option<Service>,
    /// The key of a message about the stream's address.
    pub said: Option<&'a str>,
    pub without_bar: bool,
    pub without_notices: bool,
    pub last: Option<&'a Path>,
    pub takers: &'a [Receiver],
}

/// Writes a length of time as "04:07", or as "1:04:07" if it is an hour or more.
pub fn length(seconds: i64) -> String {
    let (hours, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes:02}:{seconds:02}")
    }
}

impl Shown<'_> {
    fn t(&self, key: &str) -> String {
        self.words.t(key, &[])
    }

    pub fn tab(&self) -> View {
        let shared = self.shared && self.recording.is_none();
        let (icon, color) = match () {
            () if self.recording.is_some() => ("record", "error"),
            () if shared => ("record", "warning"),
            () => ("camera", "text"),
        };
        let breathes = self.recording.is_some();
        let color = Some(Color::theme(color));
        let mut parts = vec![Kind::Glyph { icon: icon.into(), size: TextSize::Body, color, breathes }.into()];
        let mut said = Vec::new();
        if shared {
            said.push(self.t("the_screen_is_being_recorded_or"));
        }
        // A screen reader doesn't say the times, because it would start again every second.
        let mut goes = |shows: String, says: &str| {
            parts.push(text(shows, TextSize::Body, "error"));
            said.push(self.t(says));
        };
        if let Some(left) = self.counting {
            goes(left.to_string(), "recording_starts_soon");
        } else if let Some(time) = self.recording.map(length) {
            goes(time, "recording");
        }
        if let Some(time) = self.streaming.map(length) {
            goes(format!("{} {time}", self.t("live_2")), "live");
        }
        if self.replaying {
            parts.push(glyph("replay", TextSize::Body, "accent"));
            said.push(self.t("replay_buffer_on"));
        }
        // Stop is a button of its own. A click anywhere else on the tab opens the card as usual.
        if self.recording.is_some() || self.counting.is_some() {
            let stop = glyph("stop", TextSize::Body, "error");
            let press = Kind::Press { action: "stop".into(), aside: None, child: Box::new(stop) };
            parts.push(Node::from(press).spoken(self.t("stop")));
        }
        let mut root = line(1.5, parts);
        if !said.is_empty() {
            root = root.spoken(said.join(", "));
        }
        View { root, name: self.t("screen_capture"), width: CardWidth::S, style: Style::Card, focus: None }
    }

    pub fn card(&self) -> View {
        let mut all = Vec::new();
        if self.shared && self.recording.is_none() {
            all.push(small(self.t("the_screen_is_being_recorded_or_2"), "warning").id("shared"));
        }
        all.push(self.part("screenshot", self.shots()));
        all.push(self.part("recording", self.recording()));
        all.push(self.part("replay", self.replay()));
        all.push(self.part("live", self.live()));
        let left_out = [
            ("no_bar_in_captures", self.without_bar, "withoutBar"),
            ("no_notifications_in_captures", self.without_notices, "withoutNotices"),
        ];
        let toggles = left_out.map(|(label, on, action)| {
            let (label, action) = (self.t(label), action.to_owned());
            Node::from(Kind::Toggle { label, icon: String::new(), on, action: action.clone() }).id(action)
        });
        all.push(self.part("captures", toggles.into()));
        if let Some(last) = self.last {
            let picture = Kind::Picture { path: last.to_string_lossy().into(), ratio: Some(RATIO) };
            let press = Kind::Press { action: "last".into(), aside: None, child: Box::new(picture.into()) };
            all.push(Node::from(press).id("last").spoken(self.t("open_the_last_screenshot")));
            if !self.takers.is_empty() {
                all.push(send_to(self.t("send_to"), "send", self.takers));
            }
        }
        let focus = self.asks.map(|_| "address".into());
        let root = column(3.0, all);
        let root = if self.asks.is_some() { root.back("cancel") } else { root };
        View { root, name: self.t("capture"), width: CardWidth::S, style: Style::Card, focus }
    }

    fn part(&self, heading: &str, mut children: Vec<Node>) -> Node {
        children.insert(0, Kind::Heading { text: self.t(heading) }.into());
        column(1.5, children).id(format!("part:{heading}"))
    }

    /// Returns buttons in a row. A screen reader says what each button is about before its label, as in
    /// "Recording: Area".
    fn choices(&self, of: &str, all: &[(&str, &str, &str)]) -> Node {
        let one = |(label, icon, action): &(&str, &str, &str)| {
            button(self.t(label), icon, action.to_owned()).id(action.to_owned()).spoken(self.of(of, label))
        };
        let children = all.iter().map(one).collect();
        Kind::Line { gap: 1.5, align: Align::Center, wrap: true, children }.into()
    }

    /// Returns what a screen reader says for a button or a choice in one of the parts, such as
    /// "Recording: Stop".
    fn of(&self, part: &str, label: &str) -> String {
        format!("{}: {}", self.t(part), self.t(label))
    }

    fn shots(&self) -> Vec<Node> {
        let all = [
            ("area", "area", "shot:area"),
            ("window", "window", "shot:window"),
            ("screen", "monitor", "shot:screen"),
        ];
        vec![self.choices("screenshot", &all)]
    }

    fn recording(&self) -> Vec<Node> {
        if let Some(time) = self.recording.map(length) {
            let stop = button(format!("{} · {time}", self.t("stop")), "stop", "stop").id("stop");
            let stop = stop.spoken(self.of("recording", "stop"));
            return vec![line(1.0, vec![stop])];
        }
        let sounds = [
            (Sound::None, "no_sound", "sound:none"),
            (Sound::Desktop, "desktop_sound", "sound:desktop"),
            (Sound::Both, "microphone", "sound:both"),
        ];
        let sounds = sounds.map(|(sound, label, action)| {
            let says = if sound == Sound::Both { "sound_and_microphone" } else { label };
            chip(self.t(label), self.sound == sound, action).spoken(self.t(says))
        });
        let counts = COUNTS.map(|count| {
            let seconds = [("model_data", (count as f64).into())];
            let (label, says) = match count {
                0 => (self.t("no_count_in"), self.t("no_count_in")),
                _ => (self.words.t("count_s", &seconds), self.words.t("s_count_in", &seconds)),
            };
            chip(label, self.count_in == count, format!("countIn:{count}")).spoken(says)
        });
        let row = |children| Kind::Line { gap: 1.0, align: Align::Center, wrap: true, children }.into();
        let of = [("area", "area", false), ("screen", "monitor", true)].map(|(label, icon, screen)| {
            let action = format!("target:{label}");
            let (on, says) = (self.screen == screen, self.of("recording", label));
            let chip = Kind::Chip {
                plain: false,
                label: self.t(label),
                icon: icon.into(),
                on,
                action: action.clone(),
            };
            Node::from(chip).id(action).spoken(says)
        });
        // The button that starts the recording is red and has a dot, to set it apart from the choices above
        // it.
        let dot = glyph("record", TextSize::Body, "textOnAccent");
        let label = line(1.0, vec![dot, bold(self.t("record"), TextSize::Body, "textOnAccent")]);
        let frame = Kind::Frame { color: Some(Color::theme("error")), padding: 1.0, child: Box::new(label) };
        let record = Kind::Press { action: "record".into(), aside: None, child: Box::new(frame.into()) };
        vec![
            row(of.into()),
            row(sounds.into()),
            row(counts.into()),
            line(1.5, vec![Node::from(record).id("record").spoken(self.t("record"))]),
            small(capital(&self.t("stop_it_with_on_the_pill")), "textFaint"),
        ]
    }

    fn replay(&self) -> Vec<Node> {
        let seconds = [("replay_seconds", (self.replay_seconds as f64).into())];
        let turn = if self.replaying { "turn_off" } else { "turn_on" };
        let turn = button(self.t(turn), "replay", "replay").spoken(self.of("replay", turn));
        let mut all = vec![turn.id("replay")];
        if self.replaying {
            let count = [("count", (self.replay_seconds as f64).into())];
            let says = self.words.t("save_the_last_seconds", &count);
            all.push(button(self.words.t("save_s", &seconds), "download", "save").id("save").spoken(says));
        }
        let says = capital(&self.words.t("the_last_seconds_of_the_screen", &seconds));
        vec![line(1.5, all), small(says, "textFaint")]
    }

    fn live(&self) -> Vec<Node> {
        let mut all = Vec::new();
        if let Some(service) = self.asks {
            let services =
                SERVICES.map(|one| chip(one.name(), one == service, format!("service:{}", one.name())));
            all.push(line(1.0, services.into()));
            let (says, label) = match service {
                Service::Twitch => {
                    ("twitch_creator_dashboard_settings_stream_the", "the_stream_key_not_shown")
                }
                Service::YouTube => ("youtube_studio_go_live_stream_the", "the_stream_key_not_shown"),
                Service::Other => ("the_whole_address_rtmp_or_rtmps", "the_address_not_shown"),
            };
            all.push(small(self.t(says), "textSoft"));
            let label = self.t(label).trim().trim_end_matches(':').to_owned();
            let field = Kind::SecretField { label, placeholder: String::new(), action: "address".into() };
            all.push(Node::from(field).id("address"));
        } else {
            let mut buttons = Vec::new();
            if let Some(time) = self.streaming.map(length) {
                let end = self.t("end_the_stream");
                buttons.push(button(format!("{end} · {time}"), "stop", "stream").id("stream").spoken(end));
            } else if self.can_stream {
                buttons.push(button(self.t("go_live"), "record", "stream").id("stream"));
            }
            if self.streaming.is_none() {
                let label = if self.can_stream { "change_it" } else { "set_up_streaming_now" };
                let label = self.t(label).trim_end_matches('?').to_owned();
                buttons.push(button(label, "settings", "setUp").id("setUp"));
            }
            all.push(line(1.5, buttons));
            if self.can_stream {
                all.push(small(capital(&self.t("the_screen_and_the_sound_chosen")), "textFaint"));
            }
        }
        all.extend(
            self.said.map(|said| bold(self.t(said), TextSize::Small, "textSoft").id("said").announce()),
        );
        all
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ostrobar_pill::words;
    use ostrobar_protocol::{check, message::Surroundings};

    #[test]
    fn the_times_are_shown_but_not_said() {
        let words = words(&Surroundings { language: "en".into(), ..Surroundings::default() });
        let shown = |seconds| Shown {
            words: &words,
            counting: None,
            recording: Some(seconds),
            streaming: Some(seconds),
            replaying: true,
            shared: false,
            sound: Sound::Both,
            screen: true,
            count_in: 0,
            replay_seconds: 30,
            can_stream: true,
            asks: None,
            said: None,
            without_bar: false,
            without_notices: false,
            last: None,
            takers: &[],
        };
        let tab = shown(7).tab();
        assert_eq!(tab.root.spoken.as_deref(), Some("Recording, Live, Replays are on"));
        assert_eq!(tab.root.spoken, shown(8).tab().root.spoken);
        let card = shown(7).card();
        assert_eq!(check::view(&card), check::Report::default());
        let said = |id: &str| card.root.find(id).and_then(|one| one.spoken.clone()).unwrap_or_default();
        assert_eq!(
            [said("stop"), said("stream"), said("replay"), said("save")],
            ["Recording: Stop", "End the live stream", "Replay: Turn off", "Save the last 30 seconds"]
        );
    }
}
