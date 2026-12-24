//! What the pill shows: the tab, the small card with the track, and the full player.

use crate::mpd::{Now, Track};
use ostrobar_bus::players::Player;
use ostrobar_pill::{
    Texts,
    parts::{column, column_aligned, icon_chip, line},
    texts::{join_filled, minutes_and_seconds},
};
use ostrobar_protocol::{
    look::{Align, CardWidth, Color, TextSize},
    node::{Item, Kind, Node},
    view::{Style, View},
};

/// The height of the cover on the small card, in rows of text.
const SMALL: u16 = 3;
/// The height of the cover in the full player, in rows of text.
const LARGE: u16 = 11;
/// The height of the queue, in rows of text.
const ROWS: u16 = 15;
/// The most tracks that are shown. A longer queue is cut around the track that is playing, because a view has
/// a limited size.
const MOST: usize = 1_500;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tab {
    #[default]
    Queue,
    Playlists,
}

/// Everything that the views are made from.
pub struct Music<'a> {
    pub words: &'a Texts,
    pub player: Option<&'a Player>,
    /// MPD's state, if MPD is the player that is shown.
    pub mpd: Option<&'a Now>,
    pub cover: &'a str,
    /// The queue and the playlists are shown beside the track.
    pub beside: bool,
    pub tab: Tab,
    /// How many seconds the arrow keys move in the track.
    pub step: f64,
}

impl Music<'_> {
    fn t(&self, key: &str) -> String {
        self.words.t(key, &[])
    }

    fn count(&self, key: &str, count: usize) -> String {
        self.words.t(key, &[("count", (count as f64).into())])
    }

    fn playing(&self) -> bool {
        self.player.is_some_and(|player| player.playing)
    }

    fn title(&self) -> String {
        let title = self.player.map(|player| player.title.clone()).filter(|title| !title.is_empty());
        title.unwrap_or_else(|| self.t("nothing_playing"))
    }

    fn of<'a>(&'a self, what: impl Fn(&'a Player) -> &'a String) -> &'a str {
        self.player.map_or("", |player| what(player))
    }

    /// Returns the position in the track and the track's length, in seconds. MPD's own values are used if
    /// there are any, because its player on D-Bus may lag behind after a new track.
    fn time(&self) -> (f64, f64) {
        match (self.mpd.filter(|mpd| mpd.status.length > 0.0), self.player) {
            (Some(mpd), _) => (mpd.position(), mpd.status.length),
            (None, Some(player)) if player.length > 0.0 => (player.position(), player.length),
            _ => (0.0, 0.0),
        }
    }

    fn art(&self, rows: u16) -> Node {
        let cover = Kind::Cover { path: self.cover.into(), icon: "musicNote".into(), rows };
        Node::from(cover).id("cover").spoken("")
    }

    pub fn tab(&self) -> View {
        let playing = self.playing();
        // The icon shows whether the music plays now, not what a press would do.
        let icon = Kind::Glyph {
            icon: if playing { "play" } else { "pause" }.into(),
            size: TextSize::Body,
            color: None,
            breathes: false,
        };
        let press = Kind::Press { action: "playPause".into(), aside: None, child: Box::new(icon.into()) };
        let said = self.t(if playing { "pause" } else { "play" });
        let artist = self.of(|player| &player.artist);
        let title = if artist.is_empty() { self.title() } else { format!("{artist} - {}", self.title()) };
        let title = Kind::Rolling { text: title.clone(), size: TextSize::Body, color: None, bold: false };
        let parts = vec![self.art(1), Node::from(press).spoken(said), Node::from(title).extra()];
        let (at, length) = self.time();
        let child = Box::new(line(1.5, parts));
        let root = Kind::Tinted { color: Color::theme("yellow"), at, length, runs: playing, child };
        self.view(Node::from(root).spoken(self.said()), CardWidth::S)
    }

    /// Returns what a screen reader says for the tab. Its button is called "Pause" while the music plays, which
    /// would sound as if it were paused.
    fn said(&self) -> String {
        let Some(player) = self.player else { return self.t("nothing_playing") };
        join_filled([&self.state(), &player.artist, &player.title], ", ")
    }

    fn state(&self) -> String {
        self.t(if self.playing() { "playing" } else { "paused" })
    }

    pub fn peek(&self) -> View {
        let (artist, album) = (self.of(|player| &player.artist), self.of(|player| &player.album));
        let texts = column(
            0.5,
            vec![
                rolling(self.title(), TextSize::Title, "text", true).id("title"),
                rolling(join_filled([artist, album], DOT), TextSize::Body, "textSoft", false).id("artist"),
            ],
        );
        let buttons = line(0.5, vec![self.previous(), self.play(), self.next()]);
        let right = column(2.0, vec![line(3.0, vec![buttons, texts.grow()]), self.playhead()]);
        self.view(line(3.0, vec![self.art(SMALL), right.grow()]), CardWidth::S)
    }

    pub fn full(&self) -> View {
        let track = self.track();
        let Some(mpd) = self.mpd.filter(|_| self.beside) else {
            return View { focus: Some("play".into()), ..self.view(track, CardWidth::XS) };
        };
        let root = line(4.0, vec![track, self.side(mpd).grow()]);
        View { focus: Some("play".into()), ..self.view(root, CardWidth::L) }
    }

    /// Builds the cover, the text about the track, and the buttons.
    fn track(&self) -> Node {
        let of = |what: fn(&Player) -> &String| self.player.map_or("", |player| what(player));
        let number = of(|player| &player.number);
        let number = if number.is_empty() {
            String::new()
        } else {
            self.words.t("track", &[("track_no", number.into())])
        };
        let mut rows = vec![
            self.art(LARGE),
            rolling(self.title(), TextSize::Title, "text", true).id("title"),
            rolling(of(|player| &player.artist).into(), TextSize::Medium, "accent", false).id("artist"),
            rolling(
                join_filled([of(|player| &player.album), of(|player| &player.year)], DOT),
                TextSize::Body,
                "textSoft",
                false,
            )
            .id("album"),
            rolling(join_filled([&number, &self.format()], DOT), TextSize::Small, "textFaint", false)
                .id("format"),
        ];
        let mut buttons = vec![self.previous(), self.play(), self.next()];
        if let Some(mpd) = self.mpd {
            let status = &mpd.status;
            let (icon, name) = if status.single { ("repeatOne", "repeat_one") } else { ("repeat", "repeat") };
            let repeat = icon_chip(icon, self.t(name), status.repeat || status.single, "repeat");
            buttons.insert(0, self.chip("shuffle", "shuffle", status.shuffle));
            buttons.push(repeat);
            buttons.push(self.chip("queue", "queue", self.beside));
        }
        // The buttons are above the time, as on the small card.
        rows.push(column_aligned(0.0, Align::Center, vec![line(1.5, buttons)]));
        rows.push(self.playhead());
        column(1.0, rows)
    }

    /// Returns the sound format that MPD plays, such as "44.1 kHz / 16-bit".
    fn format(&self) -> String {
        let Some((rate, bits)) = self.mpd.and_then(|mpd| mpd.status.audio) else { return String::new() };
        let khz = f64::from(rate) / 1000.0;
        let khz = self.words.number(khz, usize::from(khz.fract() != 0.0));
        self.words.t("audio_format", &[("khz", khz.as_str().into()), ("bits", f64::from(bits).into())])
    }

    fn side(&self, mpd: &Now) -> Node {
        let tab = |tab: Tab, name: &str, icon: &str| {
            let (label, action) = (self.t(&format!("tab.{name}")), format!("tab:{name}"));
            let chip = Kind::Chip {
                plain: false,
                label,
                icon: icon.into(),
                on: self.tab == tab,
                action: action.clone(),
            };
            Node::from(chip).id(action)
        };
        let about = match self.tab {
            Tab::Queue => {
                let all = length_of(mpd.queue.iter().map(|track| track.length).sum());
                let from = match mpd.status.playlist.as_str() {
                    "" => String::new(),
                    playlist => self.words.t("from", &[("last_playlist", playlist.into())]),
                };
                join_filled([&self.count("tracks", mpd.queue.len()), &all, &from], DOT)
            }
            Tab::Playlists => join_filled(
                [&self.count("saved_playlists", mpd.playlists.len()), &self.t("replace_queue_play")],
                DOT,
            ),
        };
        let top = line(
            1.5,
            vec![
                tab(Tab::Queue, "queue", "queue"),
                tab(Tab::Playlists, "playlists", "playlists"),
                rolling(about, TextSize::Small, "textFaint", false).id("about").grow(),
            ],
        );
        let (id, name, items, current) = match self.tab {
            Tab::Queue => {
                let at = mpd.status.at;
                let items = queue(&mpd.queue, at, mpd.status.playing, &self.state());
                ("tracks", "tab.queue", items, at.unwrap_or(0).to_string())
            }
            Tab::Playlists => {
                let loaded = self.t("loaded");
                let item = |name: &String| {
                    let on = *name == mpd.status.playlist;
                    let value = if on { loaded.clone() } else { String::new() };
                    let (id, label) = (name.clone(), name.clone());
                    Item { id, label, value, on, lead: "playlist".into(), ..Item::default() }
                };
                let items: Vec<_> = mpd.playlists.iter().map(item).collect();
                let current = items.iter().find(|item| item.on).or(items.first());
                let current = current.map(|item| item.id.clone()).unwrap_or_default();
                ("lists", "tab.playlists", items, current)
            }
        };
        let list = Kind::Choices {
            items,
            current,
            action: id.into(),
            at: None,
            tiles: false,
            rows: ROWS,
            empty: String::new(),
            alone: true,
        };
        column(2.0, vec![top, Node::from(list).id(id).spoken(self.t(name))])
    }

    fn playhead(&self) -> Node {
        let (at, length) = self.time();
        let said =
            [("position", length_of(at).as_str().into()), ("length", length_of(length).as_str().into())];
        let said = self.words.t("position_of", &said);
        let head =
            Kind::Playhead { at, length, runs: self.playing(), step: self.step, action: "seek".into() };
        Node::from(head).id("seek").spoken(said)
    }

    fn previous(&self) -> Node {
        self.button("previous", "previous", false)
    }

    fn next(&self) -> Node {
        self.button("next", "next", false)
    }

    fn play(&self) -> Node {
        let name = if self.playing() { "pause" } else { "play" };
        Node { id: Some("play".into()), ..self.button("playPause", name, true) }
    }

    fn button(&self, action: &str, name: &str, accent: bool) -> Node {
        let button = Kind::Button {
            label: String::new(),
            icon: name.into(),
            action: action.into(),
            accent,
            listens: String::new(),
        };
        Node::from(button).id(action).spoken(self.t(name))
    }

    fn chip(&self, name: &str, icon: &str, on: bool) -> Node {
        icon_chip(icon, self.t(name), on, name)
    }

    fn view(&self, root: Node, width: CardWidth) -> View {
        View { root, name: self.t("music"), width, style: Style::Grown, focus: None }
    }
}

/// Returns the queue as items, with the current track marked. The id of an item is its place in the queue.
/// `state` says in words whether the current track is playing.
fn queue(all: &[Track], at: Option<usize>, playing: bool, state: &str) -> Vec<Item> {
    let first = at.unwrap_or(0).saturating_sub(MOST / 2).min(all.len().saturating_sub(MOST));
    let item = |(i, track): (usize, &Track)| {
        let on = at == Some(i);
        let lead = match on {
            true => if playing { "play" } else { "pause" }.into(),
            false => (i + 1).to_string(),
        };
        let length = length_of(track.length);
        let said = || join_filled([&track.title, state, &track.artist, &track.album, &length], ", ");
        Item {
            id: i.to_string(),
            spoken: on.then(said),
            label: track.title.clone(),
            lead,
            on,
            detail: join_filled([&track.artist, &track.album], DOT),
            value: length,
            ..Item::default()
        }
    };
    all.iter().enumerate().skip(first).take(MOST).map(item).collect()
}

fn rolling(text: String, size: TextSize, color: &str, bold: bool) -> Node {
    Kind::Rolling { text, size, color: Some(Color::theme(color)), bold }.into()
}

/// What is put between texts on the same line.
const DOT: &str = "  ·  ";

/// Writes the length of a track, or a place in it.
fn length_of(seconds: f64) -> String {
    minutes_and_seconds(seconds as i64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_queue_is_shown_around_the_one_that_plays() {
        let all = vec![Track::default(); 5_000];
        let ids = |at| {
            let items = queue(&all, at, true, "playing");
            (items.len(), items[0].id.clone(), items.iter().position(|item| item.on))
        };
        assert_eq!(ids(None), (MOST, "0".into(), None));
        assert_eq!(ids(Some(3)), (MOST, "0".into(), Some(3)));
        assert_eq!(ids(Some(2_000)), (MOST, "1250".into(), Some(750)));
        assert_eq!(ids(Some(4_999)), (MOST, "3500".into(), Some(1_499)));
    }

    #[test]
    fn a_screen_reader_hears_which_one_plays() {
        let track = |title: &str| Track { title: title.into(), length: 65.0, ..Track::default() };
        let items = queue(&[track("One"), track("Two")], Some(1), false, "paused");
        assert_eq!((items[0].said(), items[1].said()), ("One, 1:05".into(), "Two, paused, 1:05".into()));
    }
}
