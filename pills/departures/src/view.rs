//! What's shown: the tab with the next departure that can be made, and the card.

use crate::{
    board::{Departure, Destination, Journey, Leg, Line, Mode, Stop},
    kept::{Kept, LONGEST_WALK, Place, directions, lines},
    reminder::{Reminder, Subject},
    search::{Found, Search},
    source::Source,
    timetable::{Limits, Timetable},
    trip::{self, Outcome, Trip},
};
use ostrobar_pill::{
    Clock, Settings, Words, number,
    parts::{
        aligned, bold, button, capital, chip, column, glyph, icon_chip, line, line_aligned, row, scroll,
        small, text,
    },
};
use ostrobar_protocol::{
    drawing::{Fill, Paint, Shape},
    look::{Align, CardWidth, Color, TextSize},
    message::Receiver,
    node::{Kind, Node},
    view::{Style, View},
};
use std::collections::HashMap;

const MINUTE: i64 = 60_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Board,
    /// Another stop is being chosen.
    Stop,
    Trip,
}

/// All that what's shown depends on.
pub struct Now<'a> {
    pub words: &'a Words,
    pub clock: Clock,
    pub settings: &'a Settings,
    pub source: &'static dyn Source,
    pub kept: &'a Kept,
    /// The one it's at; none of this provider's yet.
    pub stop: Option<&'a Place>,
    pub home: Option<&'a Place>,
    pub table: &'a Timetable,
    pub page: Page,
    pub search: &'a Search,
    pub trip: &'a Trip,
    /// Whose reminder is being chosen, by its key, and who takes one.
    pub choosing: Option<&'a str>,
    pub takers: &'a [Receiver],
    /// The last reminder that was chosen or removed on this card.
    pub rung: Option<&'a str>,
    /// Somebody shows a trip on a map.
    pub shows_trips: bool,
    /// What has left since then is still on the card.
    pub since: i64,
    pub now: i64,
}

impl Now<'_> {
    fn t(&self, key: &str) -> String {
        self.words.t(key, &[])
    }

    fn count(&self, key: &str, count: i64) -> String {
        self.words.t(key, &[("count", (count as f64).into())])
    }

    /// The next that can still be made.
    fn next(&self) -> Option<&Departure> {
        let all = self.kept.chosen(self.table.departures(), self.now);
        all.filter(|d| self.kept.can_make(d, self.now)).min_by_key(|d| d.expected)
    }

    /// When something here changes by itself: a minute has gone, or a departure. `open`: the card is too.
    pub fn changes(&self, open: bool) -> Option<i64> {
        const HALF: i64 = MINUTE / 2;
        let shown = self.kept.chosen(self.table.departures(), self.now);
        let first = self.next().map(|next| next.expected);
        shown
            .filter(|departure| !departure.gone)
            .map(|departure| departure.expected)
            .filter(|at| open || Some(*at) == first)
            .chain(self.trip.journeys(self.now).filter(|_| open).map(|journey| journey.dep))
            .map(|at| self.now + (at - self.now).rem_euclid(HALF) + 1)
            .min()
    }

    /// In how many minutes to go, for what leaves then.
    fn leaves_in(&self, at: i64) -> i64 {
        (at - self.kept.walk * MINUTE - self.now).div_euclid(MINUTE)
    }

    // ── in words ──

    /// "Now", "7 min", or the time when it's far off.
    fn countdown(&self, at: i64) -> String {
        match (at - self.now).div_euclid(MINUTE) {
            ..1 => self.t("now"),
            minutes @ 1..60 => self.count("min_short", minutes),
            _ => self.clock.time(at),
        }
    }

    fn countdown_spoken(&self, at: i64) -> String {
        match (at - self.now).div_euclid(MINUTE) {
            ..1 => self.t("now_2"),
            minutes @ 1..60 => self.count("in_minutes", minutes),
            _ => self.clock.time(at),
        }
    }

    fn platform(&self, departure: &Departure) -> String {
        let key = if departure.line.mode.is_rail() { "track" } else { "stand" };
        if departure.platform.is_empty() {
            return String::new();
        }
        self.words.t(key, &[("platform", departure.platform.as_str().into())])
    }

    /// "40 towards Tumba, in 6 minutes, leave in 1 minute"; `all` of it: also its time, delay, platform, disruptions.
    fn spoken(&self, departure: &Departure, all: bool) -> String {
        let d = departure;
        let to = [("line", d.line.name.as_str().into()), ("destination", d.destination.as_str().into())];
        let mut parts = vec![self.words.t("towards", &to)];
        if d.cancelled {
            parts.push(self.t("cancelled"));
        } else if d.has_left(self.now) {
            parts.extend([self.t("departed"), self.clock.time(d.scheduled)]);
        } else {
            parts.push(self.countdown_spoken(d.expected));
            if all {
                parts.push(self.clock.time(d.scheduled));
                if d.delay > 0 {
                    parts.push(self.count("minutes_late", d.delay));
                }
                parts.push(self.platform(d));
            }
            if self.kept.walk > 0 {
                parts.push(match self.leaves_in(d.expected) {
                    _ if !self.kept.can_make(d, self.now) => self.t("won_t_make_it"),
                    ..1 => self.t("go_now"),
                    minutes => self.count("leave_in_minutes", minutes),
                });
            }
        }
        if all {
            parts.extend(d.notes.iter().cloned());
        }
        parts.retain(|part| !part.is_empty());
        parts.join(", ")
    }

    // ── the tab ──

    pub fn tab(&self) -> View {
        let notes = self.table.board.as_ref().is_some_and(|board| !board.notes.is_empty());
        let mut warns = notes || self.table.is_stale(Limits::new(self.settings), self.now);
        let mut parts = Vec::new();
        let spoken = if let Some(next) = self.next() {
            warns |= !next.notes.is_empty();
            parts.extend([
                self.badge(&next.line),
                bold(next.destination.clone(), TextSize::Body, "text").extra(),
                text(self.countdown(next.expected), TextSize::Body, "yellow"),
            ]);
            // (the walk only when it's nearly time to go: the departure is what's looked for)
            let minutes = self.leaves_in(next.expected);
            if self.kept.walk > 0 && minutes < 3 {
                let (said, color) = if minutes < 1 {
                    (self.t("go"), "error")
                } else {
                    (self.count("min_short", minutes), "yellow")
                };
                let walk = vec![glyph("walk", TextSize::Body, color), text(said, TextSize::Body, color)];
                parts.push(line(0.5, walk));
            }
            self.spoken(next, false)
        } else {
            let why = self.why_none();
            parts.push(text(why.clone(), TextSize::Body, "textDim"));
            why
        };
        if warns {
            parts.push(glyph("warning", TextSize::Body, "error"));
        }
        self.view(line(1.5, parts).spoken(spoken), None)
    }

    fn why_none(&self) -> String {
        let key = match () {
            () if self.stop.is_none() => "choose_a_stop",
            () if self.table.board.is_some() => "no_more_departures",
            () if self.table.failed => {
                return self.words.t("no_contact_with", &[("provider_name", self.source.name().into())]);
            }
            () => "loading",
        };
        self.t(key)
    }

    // ── a line's look ──

    /// Its colour and that of the text on it: the one it's known by, its own, or its kind's.
    fn colors(&self, line: &Line) -> (Color, Color) {
        let on_theme = |name: &str| (Color::theme(name), Color::theme("textOnAccent"));
        if let Some(known) = &line.theme_color {
            return on_theme(known);
        }
        let official = self.settings.get("lineColors").is_none_or(|said| said != "theme");
        if let Some(own) = line.color.as_ref().filter(|_| official) {
            let data = |hex: &str| Color::Data { data: hex.into() };
            let ink = line.text_color.as_deref().unwrap_or(if is_light(own) { "#1a1a1a" } else { "#ffffff" });
            return (data(own), data(ink));
        }
        let kind = match line.mode {
            Mode::Metro => "metro",
            Mode::Train => "train",
            Mode::Tram => "tram",
            Mode::Bus => "bus",
            Mode::Ship => "ship",
            Mode::Taxi | Mode::Other => "",
        };
        let colors = self.settings.get("colors").and_then(|colors| colors.get(kind));
        match colors.and_then(|color| color.as_str()) {
            Some(color) => on_theme(color),
            None => (Color::theme("bgHigh"), Color::theme("text")),
        }
    }

    fn badge(&self, line: &Line) -> Node {
        self.badge_in(line, self.colors(line))
    }

    fn badge_in(&self, line: &Line, (fill, ink): (Color, Color)) -> Node {
        let name = Kind::Text {
            text: format!(" {} ", line.name),
            size: TextSize::Body,
            color: Some(ink),
            bold: true,
            wrap: false,
        };
        let badge =
            Kind::Frame { color: Some(fill), padding: 0.0, child: Box::new(Node::from(name).spoken("")) };
        badge.into()
    }

    // ── the card ──

    pub fn card(&self) -> View {
        let mut rows = vec![self.pages(), self.heading(), Kind::Separator.into()];
        let (page, focus) = match self.page {
            Page::Board => (self.board(), "stop".to_owned()),
            Page::Stop => (self.finding(), self.field_id()),
            Page::Trip if self.trip.to.is_some() && self.search.is_empty() => (self.planner(), "trip".into()),
            Page::Trip => (self.planner(), self.field_id()),
        };
        rows.extend(page);
        // (once it's chosen, back to the bell)
        let bell = self.rung.and_then(|key| id_of(&rows, &format!("bell:{key}")));
        let focus = if self.choosing.is_some() { "notify".into() } else { bell.unwrap_or(focus) };
        rows.push(self.footer());
        self.view(column(2.0, rows), Some(&focus))
    }

    fn pages(&self) -> Node {
        let trip = self.page == Page::Trip;
        line(
            1.0,
            vec![chip(self.t("departures"), !trip, "page:board"), chip(self.t("trip"), trip, "page:trip")],
        )
    }

    /// The stop and what there is to do with it.
    fn heading(&self) -> Node {
        let action = |icon: &str, action: &str, key: &str| self.icon_button(icon, action, key);
        let mut parts = Vec::new();
        if let Some(stop) = self.stop {
            let spoken = self.words.t("stop", &[("stop_name", stop.name.as_str().into())]);
            parts.push(bold(stop.name.clone(), TextSize::Title, "text").id("stop").spoken(spoken));
            let home = self.home.is_some_and(|home| home.is(stop));
            parts.push(if home {
                glyph("home", TextSize::Body, "yellow").id("home").spoken(self.t("your_home_stop"))
            } else {
                action("home", "home", "make_this_your_home_stop")
            });
        } else {
            parts.push(bold(self.t("choose_a_stop"), TextSize::Title, "text").id("stop"));
        }
        parts.push(action("find", "find", "find_a_stop"));
        if self.on_board() {
            parts.push(icon_chip("filter", self.t("lines_and_walk_time"), self.kept.filters, "fold"));
        }
        line(1.0, parts).id("heading")
    }

    /// How fresh the board is, and fetching it now: under it, out of the way.
    fn fetched(&self) -> Vec<Node> {
        if !self.on_board() {
            return Vec::new();
        }
        let time = |key| self.words.t(key, &[("time", self.clock.time(self.table.at).into())]);
        let (said, color) = match (&self.table.board, self.table.failed) {
            (Some(_), true) => (time("offline"), "error"),
            (Some(_), false) if self.table.is_stale(Limits::new(self.settings), self.now) => {
                (time("updated"), "error")
            }
            (Some(_), false) => (time("updated"), "textDim"),
            (None, true) => (self.t("no_connection"), "error"),
            (None, false) => (self.t("loading"), "textDim"),
        };
        vec![
            text(said, TextSize::Small, color).id("updated"),
            self.icon_button("refresh", "refresh", "fetch_now"),
        ]
    }

    /// The board of a stop is shown.
    fn on_board(&self) -> bool {
        self.page == Page::Board && self.stop.is_some()
    }

    /// One with only an icon; `key`: what it does, in words.
    fn icon_button(&self, icon: &str, action: &str, key: &str) -> Node {
        button(String::new(), icon, action).id(action).spoken(self.t(key))
    }

    fn board(&self) -> Vec<Node> {
        if self.stop.is_none() || self.table.board.is_none() {
            return vec![text(self.why_none(), TextSize::Body, "textDim").id("why")];
        }
        let departures = self.table.departures();
        let mut rows = Vec::new();
        if self.kept.filters {
            rows.push(self.options(departures));
            let directions = directions(&self.kept.line, departures);
            if directions.len() > 1 {
                let chip = |code: u32, label: String| {
                    chip(label, self.kept.direction == code, format!("direction:{code}"))
                };
                let mut chips = vec![chip(0, self.t("both"))];
                chips.extend(directions.iter().map(|(code, name)| chip(*code, format!("→ {name}"))));
                rows.push(wrapped(chips));
            }
        }
        if !rows.is_empty() {
            rows.push(Kind::Separator.into());
        }
        let mut seen: HashMap<String, usize> = HashMap::new();
        let list: Vec<_> = self
            .kept
            .chosen(departures, self.since)
            .map(|departure| {
                // (two of them may be the same in all that names them)
                let key = departure.key();
                let nth = seen.entry(key.clone()).and_modify(|n| *n += 1).or_default();
                self.departure(departure, &format!("{key}|{nth}"))
            })
            .collect();
        rows.push(if list.is_empty() {
            text(self.t("no_more_departures_2"), TextSize::Body, "textDim").id("why")
        } else {
            self.scrolled("departures", Kind::Table { gap: 2.0, children: list }.into())
        });
        // (the stop's own notices: under the board, not over it)
        let notes = self.table.board.as_ref().map_or(&[][..], |board| &board.notes);
        if !notes.is_empty() {
            let said = notes.join("  ·  ");
            let note =
                vec![glyph("warning", TextSize::Small, "warning"), small(said.clone(), "textSoft").grow()];
            rows.push(line(1.0, note).id("notes").spoken(said));
        }
        rows
    }

    fn scrolled(&self, id: &str, child: Node) -> Node {
        let rows = number(self.settings, "rows", 6..=40) as u16;
        scroll(rows, child).id(id)
    }

    /// The lines, and the walk to the stop.
    fn options(&self, departures: &[Departure]) -> Node {
        let chip = |name: &str, label: String| chip(label, self.kept.line == name, format!("line:{name}"));
        let mut chips = vec![chip("", self.t("all"))];
        let of = |line: &&Line| {
            let (fill, _) = self.colors(line);
            let paint = Paint { fill: Some(Fill::Color(fill)), ..Paint::default() };
            let under = Shape::Rect { x: 0.0, y: 0.0, width: 20.0, height: 2.0, radius: 1.0, paint };
            let under = Kind::Drawing { width: 20.0, height: 2.0, shapes: vec![under], areas: Vec::new() };
            column(0.5, vec![chip(&line.name, line.name.clone()), Node::from(under).spoken("")])
        };
        chips.extend(lines(departures).iter().map(of));
        let walk = self.kept.walk;
        let said = self.count("walk_to_the_stop_minutes", walk);
        let step = |icon: &str, by: i64, key: &str| {
            let action = format!("walk:{by}");
            button(String::new(), icon, &action).id(action).spoken(format!("{said}, {}", self.t(key)))
        };
        let shown = vec![
            glyph("walk", TextSize::Body, "text"),
            text(self.count("min_short", walk), TextSize::Body, "text"),
        ];
        let mut steps = Vec::new();
        if walk > 0 {
            steps.push(step("minus", -1, "less"));
        }
        steps.push(line(0.5, shown).id("walk").spoken(said.as_str()).wheel("walk"));
        if walk < LONGEST_WALK {
            steps.push(step("plus", 1, "more"));
        }
        let parts = vec![wrapped(chips).grow(), line(0.5, steps)];
        line_aligned(2.0, Align::Start, parts)
    }

    fn departure(&self, departure: &Departure, key: &str) -> Node {
        let d = departure;
        let makes = self.kept.can_make(d, self.now);
        let left = d.has_left(self.now);
        let mut how = if d.cancelled { self.t("cancelled") } else { self.clock.time(d.scheduled) };
        if !d.cancelled {
            if d.delay != 0 {
                let sign = if d.delay > 0 { "+" } else { "−" };
                how = format!("{how}  {sign}{}", self.count("min_short", d.delay.abs()));
            }
            if !d.platform.is_empty() {
                how = format!("{how}  ·  {}", self.platform(d));
            }
        }
        let (ink, color) = match () {
            () if left => ("textFaint", "textFaint"),
            () if d.cancelled || d.delay > 1 => (if makes { "text" } else { "textDim" }, "error"),
            () => (if makes { "text" } else { "textDim" }, "textDim"),
        };
        let subject = self.departure_subject(d);
        let mut middle =
            vec![bold(d.destination.clone(), TextSize::Medium, ink), text(how, TextSize::Small, color)];
        if !d.notes.is_empty() && !left {
            middle.push(text(d.notes.join(" · "), TextSize::Tiny, "error"));
        }
        let (said, size, color) = match () {
            () if d.cancelled => ("–".into(), TextSize::Title, ink),
            () if left => (self.t("departed"), TextSize::Body, ink),
            () => (self.countdown(d.expected), TextSize::Title, if makes { "yellow" } else { ink }),
        };
        let badge = if left {
            self.badge_in(&d.line, (Color::theme("bgHigh"), Color::theme("textFaint")))
        } else {
            self.badge(&d.line)
        };
        let whole =
            aligned(0.0, Align::Start, middle).id(format!("departure:{key}")).spoken(self.spoken(d, true));
        let mut middle = vec![whole];
        middle.extend(self.choices(&subject));
        let mut parts = vec![badge, column(1.0, middle).grow(), bold(said, size, color).spoken("")];
        if makes || self.kept.reminders.get(&subject.key).is_some() {
            parts.push(self.bell(&subject, key));
        }
        line(2.0, parts)
    }

    pub fn departure_subject(&self, departure: &Departure) -> Subject {
        let d = departure;
        let to = [("line", d.line.name.as_str().into()), ("destination", d.destination.as_str().into())];
        Subject { key: d.key(), depart: d.expected, label: self.words.t("towards", &to) }
    }

    pub fn journey_subject(&self, journey: &Journey) -> Subject {
        let to = self.trip.to.as_ref().map_or("", |to| to.name.as_str());
        let label = self.words.t("trip_to", &[("trip_dest", to.into())]);
        Subject { key: self.trip.key(journey), depart: journey.dep, label }
    }

    // ── a reminder ──

    /// On: there is one, and what it is. `id`: among the others on the card.
    fn bell(&self, subject: &Subject, id: &str) -> Node {
        let set = self.kept.reminders.get(&subject.key);
        let sent = |reminder: &Reminder| reminder.receipts.first().map(|receipt| receipt.icon.clone());
        let icon = match set {
            None => "notifyOff".into(),
            Some(set) => sent(set).filter(|icon| !icon.is_empty()).unwrap_or_else(|| "notify".into()),
        };
        let does = self.t(if set.is_some() { "remove_the_reminder" } else { "remind_me" });
        let spoken = format!("{does}: {}, {}", subject.label, self.clock.time(subject.depart));
        let action = format!("bell:{}", subject.key);
        let chip = Kind::Chip { label: String::new(), icon, on: set.is_some(), action };
        Node::from(chip).id(format!("bell:{id}")).spoken(spoken)
    }

    /// How to be reminded, while that's being chosen.
    fn choices(&self, subject: &Subject) -> Option<Node> {
        if self.choosing != Some(subject.key.as_str()) {
            return None;
        }
        let receipts = self.kept.reminders.get(&subject.key).map_or(&[][..], |set| &set.receipts);
        let mut all = vec![button(self.t("notify"), "notify", "notify").id("notify")];
        all.extend(self.takers.iter().map(|taker| {
            let action = format!("send:{}", taker.id);
            let on = receipts.iter().any(|receipt| receipt.to == taker.id);
            let chip = Kind::Chip {
                label: taker.label.clone(),
                icon: taker.icon.clone(),
                on,
                action: action.clone(),
            };
            Node::from(chip).id(action)
        }));
        Some(wrapped(all).back("unchoose"))
    }

    // ── finding a stop ──

    fn field_id(&self) -> String {
        format!("search:{}", self.search.round)
    }

    fn field(&self, label: &str, placeholder: &str) -> Node {
        let field = Kind::TextField {
            label: self.t(label),
            placeholder: self.t(placeholder),
            text: String::new(),
            action: "search".into(),
            edited: Some("typed".into()),
            icon: String::new(),
            picks: None,
            ready: false,
        };
        Node::from(field).id(self.field_id())
    }

    fn finding(&self) -> Vec<Node> {
        let mut rows = vec![self.field("find_a_stop", "change_stop_search")];
        let elsewhere = |home: &&Place| self.stop.is_none_or(|stop| !home.is(stop));
        if let Some(home) = self.home.filter(elsewhere).filter(|_| self.search.is_empty()) {
            rows.push(row(&home.name, self.t("your_home_stop_2"), "home", "goHome"));
        }
        rows.extend(self.found(Stop::has_departures));
        rows
    }

    fn found(&self, fits: impl Fn(&Stop) -> bool) -> Vec<Node> {
        let said = |text: String| vec![small(text, "textSoft").id("found")];
        match &self.search.found {
            Found::Nothing => said(self.t("type_at_least_two_letters")),
            Found::Coming => said(self.t("searching")),
            Found::Away => {
                said(self.words.t("no_contact_with", &[("provider_name", self.source.name().into())]))
            }
            Found::Stops(stops) => {
                let one = |(i, stop): (usize, &Stop)| {
                    let kinds = stop.modes.iter().filter_map(|mode| self.mode(*mode));
                    let kinds = kinds.collect::<Vec<_>>().join(", ");
                    let parts = [stop.locality.as_str(), &kinds];
                    let parts: Vec<_> = parts.into_iter().filter(|part| !part.is_empty()).collect();
                    row(&stop.name, parts.join("  ·  "), "mapMarker", &format!("stop:{i}"))
                };
                let fitting: Vec<_> =
                    stops.iter().enumerate().filter(|(_, stop)| fits(stop)).map(one).collect();
                if fitting.is_empty() { said(self.t("no_matches")) } else { vec![column(0.5, fitting)] }
            }
        }
    }

    fn mode(&self, mode: Mode) -> Option<String> {
        let key = match mode {
            Mode::Metro => "metro",
            Mode::Train => "train",
            Mode::Tram => "tram",
            Mode::Bus => "bus",
            Mode::Ship => "boat",
            Mode::Taxi | Mode::Other => return None,
        };
        Some(self.t(key))
    }

    // ── the trip ──

    fn planner(&self) -> Vec<Node> {
        if self.stop.is_none() {
            return vec![text(self.why_none(), TextSize::Body, "textDim").id("why")];
        }
        let mut rows = vec![self.field("trip", "to_search_stop")];
        if !self.search.is_empty() {
            rows.extend(self.found(|_| true));
            return rows;
        }
        if !self.kept.recent.is_empty() {
            let one = |(i, to): (usize, &Destination)| {
                chip(to.name.clone(), self.trip.to.as_ref() == Some(to), format!("recent:{i}"))
            };
            rows.push(wrapped(self.kept.recent.iter().enumerate().map(one).collect()));
        }
        rows.push(self.when());
        let Some(to) = &self.trip.to else {
            rows.push(text(self.t("search_for_a_stop_to_travel"), TextSize::Body, "textDim").id("why"));
            return rows;
        };
        let mut way = vec![format!("{}  →  {}", self.stop.map_or("", |stop| stop.name.as_str()), to.name)];
        if let Some(when) = self.trip.when(self.now) {
            let key = if when.arrive { "arrive_by" } else { "leave_at" };
            way.push(self.words.t(key, &[("time", self.clock.time(when.at).into())]));
            if self.trip.tomorrow {
                way.push(self.t("tomorrow"));
            }
        }
        rows.push(text(way.join("  ·  "), TextSize::Body, "textDim").id("trip"));
        let said = match &self.trip.outcome {
            Outcome::Nothing | Outcome::Coming => self.t("searching_trips"),
            Outcome::Away => self.words.t("no_contact_with", &[("provider_name", self.source.name().into())]),
            Outcome::Journeys(_) if self.trip.journeys(self.since).next().is_some() => {
                let journeys = self.trip.journeys(self.since).enumerate();
                let list = column(3.0, journeys.map(|(i, journey)| self.journey(i, journey)).collect());
                rows.push(self.scrolled("journeys", list));
                return rows;
            }
            Outcome::Journeys(_) if self.trip.mode == trip::Mode::Arrive => self.t("no_trip_arrives_in_time"),
            Outcome::Journeys(_) => self.t("no_trips_found"),
        };
        rows.push(text(said, TextSize::Body, "textDim").id("why"));
        rows
    }

    fn when(&self) -> Node {
        use trip::Mode::{Arrive, Leave, Now};
        let mode = self.trip.mode;
        let mut parts = vec![
            chip(self.t("now"), mode == Now, "mode:now"),
            chip(self.t("leave_2"), mode == Leave, "mode:leave"),
            chip(self.t("arrive"), mode == Arrive, "mode:arrive"),
        ];
        if mode != Now {
            let day = capital(&self.t(if self.trip.tomorrow { "tomorrow" } else { "today" }));
            let label = self.t(if mode == Leave { "leave_2" } else { "arrive" });
            let time = Kind::TimeField { label, minutes: self.trip.minutes, action: "time".into() };
            parts.extend([button(day, "", "day").id("day"), Node::from(time).id("time")]);
        }
        line(1.0, parts).id("when")
    }

    fn journey(&self, i: usize, journey: &Journey) -> Node {
        let j = journey;
        let mut how = format!("{} · {}", self.count("min_short", j.takes), self.changes_said(j.changes));
        if j.best {
            how = format!("★ {}  ·  {how}", self.t("best"));
        }
        let times = format!("{}  →  {}", self.clock.time(j.dep), self.clock.time(j.arr));
        let left = j.has_left(self.now);
        let (leave, color) = match self.leaves_in(j.dep) {
            _ if left => (self.t("departed"), "textFaint"),
            minutes if minutes < -1 => (self.t("won_t_make_it"), "textDim"),
            ..1 => (self.t("go_now"), "error"),
            minutes @ ..=60 => {
                (self.words.t("leave_in_min", &[("leave_in", (minutes as f64).into())]), "textDim")
            }
            _ => (self.leave_time(j), "textDim"),
        };
        let mut legs = Vec::new();
        for leg in rides(j) {
            if !legs.is_empty() {
                legs.push(text("›", TextSize::Body, "textDim"));
            }
            legs.push(if leg.walk {
                glyph("walk", TextSize::Body, "textDim")
            } else {
                self.badge(&leg.line)
            });
        }
        let parts = vec![
            line(
                2.0,
                vec![
                    bold(times, TextSize::Title, if left { "textFaint" } else { "yellow" }).grow(),
                    text(
                        how,
                        TextSize::Body,
                        match () {
                            () if left => "textFaint",
                            () if j.best => "yellow",
                            () => "textDim",
                        },
                    ),
                ],
            ),
            line(2.0, vec![line(1.0, legs).grow(), text(leave, TextSize::Small, color)]),
        ];
        let whole = column(1.0, parts).id(format!("journey:{i}")).spoken(self.journey_spoken(j));
        let subject = self.journey_subject(j);
        let mut about = vec![whole];
        about.extend(self.choices(&subject));
        let mut parts = vec![column(1.0, about).grow()];
        if self.shows_trips && j.legs.iter().any(|leg| leg.shape.len() > 1) {
            let show = button(String::new(), "map", &format!("map:{}", j.dep)).id(format!("map:{i}"));
            parts.push(show.spoken(self.t("show_the_trip_on_the_map")));
        }
        if !left || self.kept.reminders.get(&subject.key).is_some() {
            parts.push(self.bell(&subject, &format!("journey:{i}")));
        }
        line(1.0, parts)
    }

    fn leave_time(&self, journey: &Journey) -> String {
        let at = self.clock.time(journey.dep - self.kept.walk * MINUTE);
        self.words.t("leave", &[("time", at.into())])
    }

    fn changes_said(&self, changes: usize) -> String {
        if changes == 0 { self.t("direct") } else { self.count("changes", changes as i64) }
    }

    fn journey_spoken(&self, journey: &Journey) -> String {
        let j = journey;
        let times = [("departs", self.clock.time(j.dep).into()), ("arrives", self.clock.time(j.arr).into())];
        let mut parts =
            vec![self.words.t("to", &times), self.count("minutes", j.takes), self.changes_said(j.changes)];
        parts.extend(rides(j).map(|leg| if leg.walk { self.t("walk") } else { leg.line.name.clone() }));
        if j.best {
            parts.push(self.t("best"));
        }
        parts.push(match self.leaves_in(j.dep) {
            _ if j.has_left(self.now) => self.t("departed"),
            minutes if minutes < -1 => self.t("won_t_make_it"),
            ..1 => self.t("go_now"),
            minutes @ ..=60 => self.count("leave_in_minutes", minutes),
            _ => self.leave_time(j),
        });
        parts.retain(|part| !part.is_empty());
        parts.join(", ")
    }

    /// Whose data it is, as their terms want it said.
    /// The credits, and how fresh the board is.
    fn footer(&self) -> Node {
        let mut parts = self.credits();
        let fetched = self.fetched();
        if !fetched.is_empty() {
            parts.push(line(0.0, Vec::new()).grow());
            parts.extend(fetched);
        }
        line(1.0, parts)
    }

    fn credits(&self) -> Vec<Node> {
        let one = |(i, (said, _)): (usize, &(&str, &str))| {
            let child = Box::new(text(*said, TextSize::Tiny, "textFaint"));
            let action = format!("credit:{i}");
            Node::from(Kind::Press { action: action.clone(), aside: None, child }).id(action).spoken(*said)
        };
        self.source.credits().iter().enumerate().map(one).collect()
    }

    fn view(&self, root: Node, focus: Option<&str>) -> View {
        View {
            root,
            name: self.t("pill_name"),
            width: CardWidth::M,
            style: Style::Card,
            focus: focus.map(Into::into),
        }
    }
}

/// Its legs, without a walk that takes no time.
fn rides(journey: &Journey) -> impl Iterator<Item = &Leg> {
    journey.legs.iter().filter(|leg| !leg.walk || leg.dep != leg.arr)
}

fn wrapped(children: Vec<Node>) -> Node {
    Kind::Line { gap: 1.0, align: Align::Start, wrap: true, children }.into()
}

/// Dark text is read on it.
fn is_light(hex: &str) -> bool {
    let part = |at| hex.get(at..at + 2).and_then(|two| u8::from_str_radix(two, 16).ok()).unwrap_or_default();
    let [red, green, blue] = [1, 3, 5].map(|at| f64::from(part(at)) / 255.0);
    0.2126 * red + 0.7152 * green + 0.0722 * blue > 0.55
}

/// What the chip with this action is called.
fn id_of(nodes: &[Node], does: &str) -> Option<String> {
    nodes.iter().find_map(|node| match &node.kind {
        Kind::Chip { action, .. } if action == does => node.id.clone(),
        _ => node.children().iter().find_map(|child| id_of(std::slice::from_ref(child), does)),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        board::{Board, Goal, Journey, journeys},
        source::named,
    };
    use ostrobar_pill::words;
    use ostrobar_protocol::{check, message::Surroundings};
    use serde_json::{Value as Json, json};

    /// 2026-12-17 12:00 UTC.
    const NOW: i64 = 1_797_508_800_000;

    struct Pill {
        kept: Kept,
        page: Page,
        table: Timetable,
        trip: Trip,
        search: Search,
    }

    fn sample() -> Json {
        serde_json::from_str(include_str!("../samples/sl.json")).unwrap_or_default()
    }

    fn pill(board: impl FnOnce(&mut Board)) -> Pill {
        let sl = named("sl");
        let mut given = sl.and_then(|sl| sl.read_board(&sample()["board"])).unwrap_or_default();
        given.departures.sort_by_key(|departure| departure.expected);
        board(&mut given);
        let mut table = Timetable::default();
        table.came(Some(given), false, NOW);
        let stop = sl.and_then(|sl| Place::read(&json!({ "id": "9001", "name": "T-Centralen" }), sl));
        let mut kept = Kept::default();
        kept.take(stop, 5);
        Pill { kept, page: Page::Board, table, trip: Trip::default(), search: Search::default() }
    }

    fn views(pill: &Pill, language: &str) -> [View; 2] {
        let surroundings =
            Surroundings { language: language.into(), locale: "sv_SE".into(), ..Surroundings::default() };
        let words = words(&surroundings);
        let colors =
            json!({ "metro": "blue", "train": "purple", "tram": "yellow", "bus": "red", "ship": "aqua" });
        let mut settings = Settings::new();
        settings.insert("colors".into(), colors);
        let Some(source) = named("sl") else { unreachable!() };
        let now = Now {
            words: &words,
            clock: Clock::new(&surroundings, &settings),
            settings: &settings,
            source,
            kept: &pill.kept,
            stop: pill.kept.stop.as_ref(),
            home: pill.kept.stop.as_ref(),
            table: &pill.table,
            page: pill.page,
            search: &pill.search,
            trip: &pill.trip,
            choosing: None,
            takers: &[],
            rung: None,
            shows_trips: false,
            since: NOW,
            now: NOW,
        };
        let views = [now.tab(), now.card()];
        for view in &views {
            assert_eq!(check::view(view), check::Report::default());
        }
        views
    }

    /// Everything a screen reader says in it.
    fn said(node: &Node) -> Vec<String> {
        match (&node.spoken, &node.kind) {
            (Some(spoken), _) => vec![spoken.clone()],
            (None, Kind::Text { text, .. }) => vec![text.clone()],
            _ => node.children().iter().flat_map(said).collect(),
        }
    }

    #[test]
    fn the_tab_says_the_next_one_that_can_be_made() {
        let [tab, _] = views(&pill(|_| {}), "en");
        assert!(tab.root.is_whole() && tab.root.has_extra());
        assert_eq!(said(&tab.root), ["10 towards Kungsträdgården, in 5 minutes, go now"]);
        let none = pill(|board| board.departures.clear());
        assert_eq!(said(&views(&none, "en")[0].root), ["no more departures"]);
    }

    #[test]
    fn a_departure_is_said_in_whole_words() {
        let [_, card] = views(&pill(|_| {}), "en");
        let all = said(&card.root);
        let has = |words: &str| assert!(all.iter().any(|said| said.contains(words)), "{words}: {all:#?}");
        has("4 minutes late, track 3, leave in 10 minutes, Short trains");
        has("10 towards Kungsträdgården, in 5 minutes");
        has("13 towards Norsborg, Cancelled");
        has("The lift is out of order");
        has("Based on information from Trafiklab.se (SL)");
        assert!(!all.iter().any(|said| said.contains("Walk to the stop")), "the filters are folded at first");
        let mut shown = pill(|_| {});
        shown.kept.filters = true;
        let all = said(&views(&shown, "en")[1].root);
        assert!(all.iter().any(|said| said.contains("Walk to the stop: 5 minutes, less")), "{all:#?}");
    }

    #[test]
    fn one_that_left_is_said_to_have() {
        let left = pill(|board| board.departures[0].gone = true);
        let [tab, card] = views(&left, "en");
        assert!(!said(&tab.root)[0].contains("Kungsträdgården"));
        let all = said(&card.root);
        assert!(
            all.iter().any(|said| said.starts_with("10 towards Kungsträdgården, departed, ")),
            "{all:#?}"
        );
    }

    #[test]
    fn two_alike_are_both_shown() {
        let twice = pill(|board| board.departures.push(board.departures[0].clone()));
        let [_, card] = views(&twice, "en");
        assert_eq!(said(&card.root).iter().filter(|said| said.starts_with("10 towards")).count(), 2);
    }

    #[test]
    fn a_trip_is_said_in_whole_words() {
        let mut pill = pill(|_| {});
        pill.page = Page::Trip;
        let found = named("sl").and_then(|sl| sl.read_trip(&sample()["trip"])).unwrap_or_default();
        let found: Vec<Journey> = journeys(found, None, true, NOW);
        pill.trip.go(Destination { name: "Nacka".into(), goal: Goal::Stop("1".into()) }, NOW);
        assert!(pill.trip.start(NOW).is_some());
        pill.trip.came(1, Some(found), NOW);
        let all = said(&views(&pill, "en")[1].root);
        let trip = all.iter().find(|said| said.contains("1 change")).cloned().unwrap_or_default();
        assert!(
            trip.ends_with("29 minutes, 1 change, 14, walk, 474, leave in 7 minutes")
                || trip.ends_with("28 minutes, 1 change, 14, walk, 474, leave in 7 minutes"),
            "{all:#?}"
        );
        assert!(all.iter().any(|said| said == "T-Centralen  →  Nacka"));
    }

    #[test]
    fn it_wakes_as_a_minute_goes() {
        let pill = pill(|_| {});
        let words = words(&Surroundings::default());
        let settings = Settings::new();
        let Some(source) = named("sl") else { unreachable!() };
        let changes = |now, open| {
            let shown = Now {
                words: &words,
                clock: Clock::default(),
                settings: &settings,
                source,
                kept: &pill.kept,
                stop: None,
                home: None,
                table: &pill.table,
                page: pill.page,
                search: &pill.search,
                trip: &pill.trip,
                choosing: None,
                takers: &[],
                rung: None,
                shows_trips: false,
                since: NOW,
                now,
            };
            shown.changes(open).map(|at| at - now)
        };
        // (it's the one at 13:05:00 that's next, then the one at 13:15:30)
        assert_eq!(changes(NOW, false), Some(1));
        assert_eq!(changes(NOW + 1, false), Some(MINUTE / 2));
        assert_eq!(changes(NOW + MINUTE, true), Some(1));
    }
}
