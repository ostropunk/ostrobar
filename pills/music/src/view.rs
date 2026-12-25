//! What the pill shows: the tab, the small card with the track, and the full player.

use crate::mpd::{MpdState, Track};
use ostrobar_bus::players::Player;
use ostrobar_pill::{
    Texts,
    elements::{column, column_aligned, icon_chip, line},
    texts::{format_duration, join_filled},
};
use ostrobar_protocol::{
    look::{Align, CardWidth, Color, TextSize},
    node::{ChoiceItem, Kind, Node},
    view::{Style, View},
};

/// The height of the cover on the small card, in rows of text.
const SMALL_COVER_ROWS: u16 = 3;
/// The height of the cover in the full player, in rows of text.
const LARGE_COVER_ROWS: u16 = 11;
/// The height of the queue, in rows of text.
const QUEUE_ROWS: u16 = 15;
/// The most tracks that are shown. A longer queue is cut around the track that is playing, because a view has
/// a limited size.
const MAX_TRACKS: usize = 1_500;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tab {
    #[default]
    Queue,
    Playlists,
}

/// Everything that the views are made from.
pub struct ViewData<'a> {
    pub texts: &'a Texts,
    pub player: Option<&'a Player>,
    /// MPD's state, if MPD is the player that is shown.
    pub mpd_state: Option<&'a MpdState>,
    pub cover_path: &'a str,
    /// The queue and the playlists are shown beside the track.
    pub is_queue_shown: bool,
    pub selected_tab: Tab,
    /// How many seconds the arrow keys move in the track.
    pub seek_seconds: f64,
}

impl ViewData<'_> {
    fn t(&self, key: &str) -> String {
        self.texts.t(key, &[])
    }

    fn count_text(&self, key: &str, count: usize) -> String {
        self.texts.t(key, &[("count", (count as f64).into())])
    }

    fn is_playing(&self) -> bool {
        self.player.is_some_and(|player| player.is_playing)
    }

    fn title(&self) -> String {
        let title = self.player.map(|player| player.title.clone()).filter(|title| !title.is_empty());
        title.unwrap_or_else(|| self.t("nothing_playing"))
    }

    fn player_text<'a>(&'a self, field: impl Fn(&'a Player) -> &'a String) -> &'a str {
        self.player.map_or("", |player| field(player))
    }

    /// Returns the position in the track and the track's length, in seconds. MPD's own values are used if
    /// there are any, because its player on D-Bus may lag behind after a new track.
    fn position_and_length(&self) -> (f64, f64) {
        match (self.mpd_state.filter(|mpd| mpd.status.length > 0.0), self.player) {
            (Some(mpd), _) => (mpd.position(), mpd.status.length),
            (None, Some(player)) if player.length > 0.0 => (player.position(), player.length),
            _ => (0.0, 0.0),
        }
    }

    fn cover_node(&self, rows: u16) -> Node {
        let cover = Kind::Cover { path: self.cover_path.into(), icon: "musicNote".into(), rows };
        Node::from(cover).id("cover").spoken("")
    }

    pub fn tab(&self) -> View {
        let is_playing = self.is_playing();
        // The icon shows whether the music plays now, not what a press would do.
        let icon = Kind::Glyph {
            icon: if is_playing { "play" } else { "pause" }.into(),
            size: TextSize::Body,
            color: None,
            breathes: false,
        };
        let press = Kind::Press { action: "playPause".into(), aside: None, child: Box::new(icon.into()) };
        let action_name = self.t(if is_playing { "pause" } else { "play" });
        let artist = self.player_text(|player| &player.artist);
        let title = if artist.is_empty() { self.title() } else { format!("{artist} - {}", self.title()) };
        let title = Kind::Marquee { text: title.clone(), size: TextSize::Body, color: None, bold: false };
        let parts =
            vec![self.cover_node(1), Node::from(press).spoken(action_name), Node::from(title).extra()];
        let (position, length) = self.position_and_length();
        let child = Box::new(line(1.5, parts));
        let root =
            Kind::Tinted { color: Color::theme("yellow"), at: position, length, runs: is_playing, child };
        self.view(Node::from(root).spoken(self.tab_spoken_text()), CardWidth::S)
    }

    /// Returns what a screen reader says for the tab. Its button is called "Pause" while the music plays, which
    /// would sound as if it were paused.
    fn tab_spoken_text(&self) -> String {
        let Some(player) = self.player else { return self.t("nothing_playing") };
        join_filled([&self.state_text(), &player.artist, &player.title], ", ")
    }

    fn state_text(&self) -> String {
        self.t(if self.is_playing() { "playing" } else { "paused" })
    }

    pub fn peek(&self) -> View {
        let (artist, album) =
            (self.player_text(|player| &player.artist), self.player_text(|player| &player.album));
        let texts = column(
            0.5,
            vec![
                rolling_text(self.title(), TextSize::Title, "text", true).id("title"),
                rolling_text(join_filled([artist, album], SEPARATOR), TextSize::Body, "textSoft", false)
                    .id("artist"),
            ],
        );
        let buttons = line(0.5, vec![self.previous_button(), self.play_button(), self.next_button()]);
        let right_column = column(2.0, vec![line(3.0, vec![buttons, texts.grow()]), self.playhead()]);
        self.view(line(3.0, vec![self.cover_node(SMALL_COVER_ROWS), right_column.grow()]), CardWidth::S)
    }

    pub fn full_card(&self) -> View {
        let track_column = self.track_column();
        let Some(mpd) = self.mpd_state.filter(|_| self.is_queue_shown) else {
            return View { focus: Some("play".into()), ..self.view(track_column, CardWidth::XS) };
        };
        let root = line(4.0, vec![track_column, self.lists_column(mpd).grow()]);
        View { focus: Some("play".into()), ..self.view(root, CardWidth::L) }
    }

    /// Builds the cover, the text about the track, and the buttons.
    fn track_column(&self) -> Node {
        let player_text = |field: fn(&Player) -> &String| self.player.map_or("", |player| field(player));
        let track_number = player_text(|player| &player.track_number);
        let track_text = if track_number.is_empty() {
            String::new()
        } else {
            self.texts.t("track", &[("track_no", track_number.into())])
        };
        let mut rows = vec![
            self.cover_node(LARGE_COVER_ROWS),
            rolling_text(self.title(), TextSize::Title, "text", true).id("title"),
            rolling_text(player_text(|player| &player.artist).into(), TextSize::Medium, "accent", false)
                .id("artist"),
            rolling_text(
                join_filled(
                    [player_text(|player| &player.album), player_text(|player| &player.year)],
                    SEPARATOR,
                ),
                TextSize::Body,
                "textSoft",
                false,
            )
            .id("album"),
            rolling_text(
                join_filled([&track_text, &self.audio_format()], SEPARATOR),
                TextSize::Small,
                "textFaint",
                false,
            )
            .id("format"),
        ];
        let mut buttons = vec![self.previous_button(), self.play_button(), self.next_button()];
        if let Some(mpd) = self.mpd_state {
            let status = &mpd.status;
            let (icon, name_key) =
                if status.single { ("repeatOne", "repeat_one") } else { ("repeat", "repeat") };
            let repeat = icon_chip(icon, self.t(name_key), status.repeat || status.single, "repeat");
            buttons.insert(0, self.chip("shuffle", "shuffle", status.shuffle));
            buttons.push(repeat);
            buttons.push(self.chip("queue", "queue", self.is_queue_shown));
        }
        // The buttons are above the time, as on the small card.
        rows.push(column_aligned(0.0, Align::Center, vec![line(1.5, buttons)]));
        rows.push(self.playhead());
        column(1.0, rows)
    }

    /// Returns the sound format that MPD plays, such as "44.1 kHz / 16-bit".
    fn audio_format(&self) -> String {
        let Some((sample_rate, bits)) = self.mpd_state.and_then(|mpd| mpd.status.audio_format) else {
            return String::new();
        };
        let khz = f64::from(sample_rate) / 1000.0;
        let khz = self.texts.format_number(khz, usize::from(khz.fract() != 0.0));
        self.texts.t("audio_format", &[("khz", khz.as_str().into()), ("bits", f64::from(bits).into())])
    }

    fn lists_column(&self, mpd: &MpdState) -> Node {
        let tab_chip = |tab: Tab, name: &str, icon: &str| {
            let (label, action) = (self.t(&format!("tab.{name}")), format!("tab:{name}"));
            let chip = Kind::Chip {
                plain: false,
                label,
                icon: icon.into(),
                on: self.selected_tab == tab,
                action: action.clone(),
            };
            Node::from(chip).id(action)
        };
        let summary = match self.selected_tab {
            Tab::Queue => {
                let total_length = format_length(mpd.queue.iter().map(|track| track.length).sum());
                let playlist_text = match mpd.status.last_loaded_playlist.as_str() {
                    "" => String::new(),
                    playlist => self.texts.t("from", &[("last_playlist", playlist.into())]),
                };
                join_filled(
                    [&self.count_text("tracks", mpd.queue.len()), &total_length, &playlist_text],
                    SEPARATOR,
                )
            }
            Tab::Playlists => join_filled(
                [&self.count_text("saved_playlists", mpd.playlists.len()), &self.t("replace_queue_play")],
                SEPARATOR,
            ),
        };
        let top_line = line(
            1.5,
            vec![
                tab_chip(Tab::Queue, "queue", "queue"),
                tab_chip(Tab::Playlists, "playlists", "playlists"),
                rolling_text(summary, TextSize::Small, "textFaint", false).id("about").grow(),
            ],
        );
        let (id, name_key, items, current_id) = match self.selected_tab {
            Tab::Queue => {
                let current_index = mpd.status.current_index;
                let items = queue_items(&mpd.queue, current_index, mpd.status.is_playing, &self.state_text());
                ("tracks", "tab.queue", items, current_index.unwrap_or(0).to_string())
            }
            Tab::Playlists => {
                let loaded = self.t("loaded");
                let item = |name: &String| {
                    let is_loaded = *name == mpd.status.last_loaded_playlist;
                    let value = if is_loaded { loaded.clone() } else { String::new() };
                    let (id, label) = (name.clone(), name.clone());
                    ChoiceItem {
                        id,
                        label,
                        value,
                        on: is_loaded,
                        lead: "playlist".into(),
                        ..ChoiceItem::default()
                    }
                };
                let items: Vec<_> = mpd.playlists.iter().map(item).collect();
                let current_item = items.iter().find(|item| item.on).or(items.first());
                let current_id = current_item.map(|item| item.id.clone()).unwrap_or_default();
                ("lists", "tab.playlists", items, current_id)
            }
        };
        let list = Kind::Choices {
            items,
            marked: current_id,
            action: id.into(),
            mark_moved: None,
            tiles: false,
            rows: QUEUE_ROWS,
            empty: String::new(),
            takes_focus: true,
        };
        column(2.0, vec![top_line, Node::from(list).id(id).spoken(self.t(name_key))])
    }

    fn playhead(&self) -> Node {
        let (position, length) = self.position_and_length();
        let values = [
            ("position", format_length(position).as_str().into()),
            ("length", format_length(length).as_str().into()),
        ];
        let spoken_text = self.texts.t("position_of", &values);
        let playhead = Kind::Playhead {
            at: position,
            length,
            runs: self.is_playing(),
            step: self.seek_seconds,
            action: "seek".into(),
        };
        Node::from(playhead).id("seek").spoken(spoken_text)
    }

    fn previous_button(&self) -> Node {
        self.button("previous", "previous", false)
    }

    fn next_button(&self) -> Node {
        self.button("next", "next", false)
    }

    fn play_button(&self) -> Node {
        let name = if self.is_playing() { "pause" } else { "play" };
        Node { id: Some("play".into()), ..self.button("playPause", name, true) }
    }

    fn button(&self, action: &str, name: &str, is_accented: bool) -> Node {
        let button = Kind::Button {
            label: String::new(),
            icon: name.into(),
            action: action.into(),
            accent: is_accented,
            key_prompt: String::new(),
        };
        Node::from(button).id(action).spoken(self.t(name))
    }

    fn chip(&self, name: &str, icon: &str, is_on: bool) -> Node {
        icon_chip(icon, self.t(name), is_on, name)
    }

    fn view(&self, root: Node, width: CardWidth) -> View {
        View { root, title: self.t("music"), width, style: Style::Grown, focus: None }
    }
}

/// Returns the queue as items, with the current track marked. The id of an item is its place in the queue.
/// `state_text` says in words whether the current track is playing.
fn queue_items(
    tracks: &[Track],
    current_index: Option<usize>,
    is_playing: bool,
    state_text: &str,
) -> Vec<ChoiceItem> {
    let first_index = current_index
        .unwrap_or(0)
        .saturating_sub(MAX_TRACKS / 2)
        .min(tracks.len().saturating_sub(MAX_TRACKS));
    let item = |(i, track): (usize, &Track)| {
        let is_current = current_index == Some(i);
        let lead = match is_current {
            true => if is_playing { "play" } else { "pause" }.into(),
            false => (i + 1).to_string(),
        };
        let length = format_length(track.length);
        let spoken_text =
            || join_filled([&track.title, state_text, &track.artist, &track.album, &length], ", ");
        ChoiceItem {
            id: i.to_string(),
            spoken: is_current.then(spoken_text),
            label: track.title.clone(),
            lead,
            on: is_current,
            detail: join_filled([&track.artist, &track.album], SEPARATOR),
            value: length,
            ..ChoiceItem::default()
        }
    };
    tracks.iter().enumerate().skip(first_index).take(MAX_TRACKS).map(item).collect()
}

fn rolling_text(text: String, size: TextSize, color: &str, is_bold: bool) -> Node {
    Kind::Marquee { text, size, color: Some(Color::theme(color)), bold: is_bold }.into()
}

/// What is put between texts on the same line.
const SEPARATOR: &str = "  ·  ";

/// Writes the length of a track, or a place in it.
fn format_length(seconds: f64) -> String {
    format_duration(seconds as i64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_queue_is_shown_around_the_one_that_plays() {
        let tracks = vec![Track::default(); 5_000];
        let shown_range = |current_index| {
            let items = queue_items(&tracks, current_index, true, "playing");
            (items.len(), items[0].id.clone(), items.iter().position(|item| item.on))
        };
        assert_eq!(shown_range(None), (MAX_TRACKS, "0".into(), None));
        assert_eq!(shown_range(Some(3)), (MAX_TRACKS, "0".into(), Some(3)));
        assert_eq!(shown_range(Some(2_000)), (MAX_TRACKS, "1250".into(), Some(750)));
        assert_eq!(shown_range(Some(4_999)), (MAX_TRACKS, "3500".into(), Some(1_499)));
    }

    #[test]
    fn a_screen_reader_hears_which_one_plays() {
        let track = |title: &str| Track { title: title.into(), length: 65.0, ..Track::default() };
        let items = queue_items(&[track("One"), track("Two")], Some(1), false, "paused");
        assert_eq!(
            (items[0].spoken_text(), items[1].spoken_text()),
            ("One, 1:05".into(), "Two, paused, 1:05".into())
        );
    }
}
