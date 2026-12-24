//! What the pill shows: the tab with the next departure that the user can catch, and the card.

use crate::{
    board::{Departure, Destination, Journey, Leg, Line, Mode, Stop},
    kept::{Kept, LONGEST_WALK, Place, directions, lines},
    reminder::{Reminder, Subject},
    search::{Found, Search},
    source::Service,
    timetable::{Limits, Timetable},
    trip::{self, Outcome, Trip},
};
use ostrobar_pill::{
    Clock, Settings, Texts, number_setting,
    parts::{
        TextField, bold_text, button, capitalize, chip, column, column_aligned, glyph, line, line_aligned,
        plain_chip, pressable, row, scroll, small_text, text, wrapped_line,
    },
    texts::join_filled,
};
use ostrobar_protocol::{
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
    /// The user is looking for another stop.
    Stop,
    Trip,
}

/// The choices that decide what the board shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Choice {
    Lines,
    Direction,
    Walk,
}

impl Choice {
    pub const ALL: [Self; 3] = [Self::Lines, Self::Direction, Self::Walk];

    pub fn name(self) -> &'static str {
        match self {
            Self::Lines => "lines",
            Self::Direction => "direction",
            Self::Walk => "walk",
        }
    }

    /// Returns the action that unfolds these choices, or folds them again.
    pub fn action(self) -> String {
        format!("fold:{}", self.name())
    }
}

/// Everything that the views depend on.
pub struct Now<'a> {
    pub words: &'a Texts,
    pub clock: Clock,
    pub settings: &'a Settings,
    pub source: Service,
    pub kept: &'a Kept,
    /// The stop that the board is at. None until a stop from this provider has been chosen.
    pub stop: Option<&'a Place>,
    pub home: Option<&'a Place>,
    pub table: &'a Timetable,
    pub page: Page,
    pub search: &'a Search,
    pub trip: &'a Trip,
    /// The key of the departure or trip that the user is choosing a reminder for.
    pub choosing: Option<&'a str>,
    /// The pills that can take a reminder.
    pub takers: &'a [Receiver],
    /// Which choices are unfolded.
    pub unfolded: Option<Choice>,
    /// The action of the button that gets the keyboard focus back.
    pub back_to: Option<&'a str>,
    /// There is a pill that can show a trip on a map.
    pub shows_trips: bool,
    /// Departures that have left since this time are still on the card.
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

    /// Returns the next departure that the user can still catch.
    fn next(&self) -> Option<&Departure> {
        let all = self.kept.chosen(self.table.departures(), self.now);
        all.filter(|d| self.kept.can_make(d, self.now)).min_by_key(|d| d.expected)
    }

    /// Returns when something shown here changes by itself, because a minute has passed or a departure has
    /// left. `open` says whether the card is open too.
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

    /// Returns in how many minutes the user has to leave for something that departs at `at`.
    fn leaves_in(&self, at: i64) -> i64 {
        (at - self.kept.walk * MINUTE - self.now).div_euclid(MINUTE)
    }

    // ── in words ──

    /// Returns "Now", "7 min", or the time if it is far away.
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

    /// Returns a departure as a sentence, such as "40 towards Tumba, in 6 minutes, leave in 1 minute".
    fn spoken(&self, departure: &Departure) -> String {
        let d = departure;
        let to = [("line", d.line.name.as_str().into()), ("destination", d.destination.as_str().into())];
        let mut parts = vec![self.words.t("towards", &to)];
        if d.cancelled {
            parts.push(self.t("cancelled"));
        } else if d.has_left(self.now) {
            parts.extend([self.t("departed"), self.clock.time(d.scheduled)]);
        } else {
            parts.push(self.countdown_spoken(d.expected));
            if self.kept.walk > 0 {
                parts.push(match self.leaves_in(d.expected) {
                    _ if !self.kept.can_make(d, self.now) => self.t("won_t_make_it"),
                    ..1 => self.t("go_now"),
                    minutes => self.count("leave_in_minutes", minutes),
                });
            }
        }
        join_filled(parts, ", ")
    }

    /// Returns the rest that there is to say about a departure: the time, the delay, the platform and any
    /// disruptions.
    fn details(&self, departure: &Departure) -> String {
        let d = departure;
        let mut parts = Vec::new();
        if !d.cancelled && !d.has_left(self.now) {
            parts.push(self.clock.time(d.scheduled));
            if d.delay > 0 {
                parts.push(self.count("minutes_late", d.delay));
            }
            parts.push(self.platform(d));
        }
        parts.extend(d.notes.iter().cloned());
        join_filled(parts, ", ")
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
                bold_text(next.destination.clone(), TextSize::Body, "text").extra(),
                text(self.countdown(next.expected), TextSize::Body, "yellow"),
            ]);
            // The walk is only shown when it is nearly time to leave, because the departure is what the user
            // looks for.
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
            self.spoken(next)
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

    /// Returns a line's colour and the colour of the text on it. It is the colour that people know the line
    /// by, or else the provider's colour for it, or else the colour for its kind.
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
        let mut rows = Vec::new();
        if self.source.plans_trips() {
            rows.push(self.pages());
        }
        rows.push(self.heading());
        if self.on_board() {
            rows.push(self.chosen(self.table.departures()));
        }
        rows.push(Kind::Separator.into());
        let (page, focus) = match self.page {
            Page::Board => (self.board(), "stop".to_owned()),
            Page::Stop => (self.finding(), self.field_id()),
            Page::Trip if self.trip.to.is_some() && self.search.is_empty() => (self.planner(), "trip".into()),
            Page::Trip => (self.planner(), self.field_id()),
        };
        rows.extend(page);
        let back = self.back_to.and_then(|action| id_of(&rows, action));
        let focus = if self.choosing.is_some() { "notify".into() } else { back.unwrap_or(focus) };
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

    /// Returns the row with the stop's name and the buttons for the stop.
    fn heading(&self) -> Node {
        let action = |icon: &str, action: &str, key: &str| self.icon_button(icon, action, key);
        let mut parts = Vec::new();
        if let Some(stop) = self.stop {
            let spoken = self.words.t("stop", &[("stop_name", stop.name.as_str().into())]);
            parts.push(bold_text(stop.name.clone(), TextSize::Title, "text").id("stop").spoken(spoken));
            let home = self.home.is_some_and(|home| home.is(stop));
            parts.push(if home {
                glyph("home", TextSize::Body, "yellow").id("home").spoken(self.t("your_home_stop")).announce()
            } else {
                action("home", "home", "make_this_your_home_stop")
            });
        } else {
            parts.push(bold_text(self.t("choose_a_stop"), TextSize::Title, "text").id("stop"));
        }
        parts.push(action("find", "find", "find_a_stop"));
        line(1.0, parts).id("heading")
    }

    /// Returns how fresh the board is, and a button to fetch it now. They are at the bottom of the card, out
    /// of the way.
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

    /// Whether the card shows the board of a stop.
    fn on_board(&self) -> bool {
        self.page == Page::Board && self.stop.is_some()
    }

    /// Returns a button with only an icon. `key` is the text that says what it does.
    fn icon_button(&self, icon: &str, action: &str, key: &str) -> Node {
        button(String::new(), icon, action).id(action).spoken(self.t(key))
    }

    fn board(&self) -> Vec<Node> {
        if self.stop.is_none() || self.table.board.is_none() {
            return vec![text(self.why_none(), TextSize::Body, "textDim").id("why")];
        }
        let departures = self.table.departures();
        let mut rows = Vec::new();
        let mut seen: HashMap<String, usize> = HashMap::new();
        let list: Vec<_> = self
            .kept
            .chosen(departures, self.since)
            .map(|departure| {
                // Two departures can have the same key, so each also gets a number.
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
        // Messages about the stop itself are below the board and not above it.
        let notes = self.table.board.as_ref().map_or(&[][..], |board| &board.notes);
        if !notes.is_empty() {
            let said = notes.join("  ·  ");
            let note = vec![
                glyph("warning", TextSize::Small, "warning"),
                small_text(said.clone(), "textSoft").grow(),
            ];
            rows.push(line(1.0, note).id("notes").spoken(said));
        }
        rows
    }

    fn scrolled(&self, id: &str, child: Node) -> Node {
        let rows = number_setting(self.settings, "rows", 6..=40) as u16;
        scroll(rows, child).id(id)
    }

    // ── what's on the board ──

    /// Returns the headings for the lines, the direction and the walk. Each one unfolds its choices.
    fn chosen(&self, departures: &[Departure]) -> Node {
        let kept = self.kept;
        let lines = match kept.kind.and_then(|kind| self.mode(kind)) {
            Some(kind) => (None, capitalize(&kind)),
            None if kept.lines.is_empty() => (None, self.t("all_lines")),
            None => (Some(self.t("line")), kept.lines.join(", ")),
        };
        let mut parts = vec![self.choice_said(Choice::Lines, lines)];
        let directions = kept.line().map(|line| directions(line, departures)).unwrap_or_default();
        if directions.len() > 1 {
            let one = directions.iter().find(|(code, _)| *code == kept.direction);
            let way = match one {
                Some((_, name)) => (Some(self.t("to_2")), (*name).into()),
                None => (None, self.t("both_ways")),
            };
            parts.push(self.choice_said(Choice::Direction, way));
        }
        let walk =
            vec![glyph("walk", TextSize::Small, "textDim"), chosen_text(self.count("min_short", kept.walk))];
        let said = self.count("walk_to_the_stop_minutes", kept.walk);
        parts.push(self.heading_of(Choice::Walk, walk, said).wheel("walk"));
        let mut rows = vec![line(2.0, parts)];
        rows.extend(match self.unfolded {
            Some(Choice::Lines) => Some(self.line_choices(departures)),
            Some(Choice::Direction) if directions.len() > 1 => {
                let one = |code: u32, name: String| {
                    plain_chip(name, kept.direction == code, format!("direction:{code}"))
                };
                let mut words = vec![one(0, self.t("both_ways"))];
                words.extend(directions.iter().map(|(code, name)| one(*code, (*name).into())));
                Some(grouped(format!("direction:{}", kept.direction), wrapped_line(0.5, words)))
            }
            Some(Choice::Walk) => Some(self.walk_choice()),
            _ => None,
        });
        let unfolded = rows.len() > 1;
        // This part has the same id whether the choices are unfolded or not, so that what is below it isn't
        // made again.
        let all = column(2.0, rows).id("chosen");
        // Esc folds the choices, also when the keyboard focus is on a heading.
        if unfolded { all.back("fold") } else { all }
    }

    /// Returns a heading such as "Line 4 ⌄".
    fn choice_said(&self, choice: Choice, (what, chosen): (Option<String>, String)) -> Node {
        let spoken = what.iter().chain([&chosen]).cloned().collect::<Vec<_>>().join(" ");
        let mut parts: Vec<_> = what.map(|what| text(what, TextSize::Small, "textDim")).into_iter().collect();
        parts.push(chosen_text(chosen));
        self.heading_of(choice, parts, spoken)
    }

    fn heading_of(&self, choice: Choice, mut parts: Vec<Node>, spoken: String) -> Node {
        let icon = if self.unfolded == Some(choice) { "chevronUp" } else { "chevronDown" };
        parts.push(glyph(icon, TextSize::Tiny, "textDim"));
        pressable(line(1.0, parts), choice.action(), spoken)
    }

    /// Returns the choices for the lines: all of them, all of one kind, or single lines.
    fn line_choices(&self, departures: &[Departure]) -> Node {
        let kept = self.kept;
        let one = |name: &str| {
            plain_chip(name, kept.lines.iter().any(|chosen| chosen == name), format!("line:{name}"))
        };
        let here = lines(departures);
        let all = plain_chip(self.t("all"), kept.kind.is_none() && kept.lines.is_empty(), "lines");
        // These lines are chosen, but no departures have them right now. They are listed so that the user can
        // remove them.
        let gone = kept.lines.iter().filter(|name| !here.iter().any(|line| line.name == **name));
        let mut first = vec![all];
        first.extend(gone.map(|name| one(name)));
        let kinds: Vec<_> = here.chunk_by(|a, b| a.mode == b.mode).collect();
        if let [only] = kinds.as_slice() {
            first.extend(only.iter().map(|line| one(&line.name)));
            return grouped("lines".into(), wrapped_line(0.5, first));
        }
        let kind = |kind: &&[&Line]| {
            let mode = kind[0].mode;
            let name = match mode.name() {
                Some(name) => {
                    plain_chip(capitalize(&self.t(name)), kept.kind == Some(mode), format!("kind:{name}"))
                }
                None => text("", TextSize::Small, "textSoft"),
            };
            let words = wrapped_line(0.5, kind.iter().map(|line| one(&line.name)).collect());
            line_aligned(1.0, Align::Start, vec![name, words.grow()])
        };
        let table = Kind::Table { gap: 0.5, children: kinds.iter().map(kind).collect() };
        grouped("lines".into(), column(0.5, vec![wrapped_line(0.5, first), table.into()]))
    }

    fn walk_choice(&self) -> Node {
        let walk = self.kept.walk;
        let said = self.count("walk_to_the_stop_minutes", walk);
        let step = |icon: &str, by: i64, key: &str| {
            let action = format!("walk:{by}");
            button(String::new(), icon, &action).id(action).spoken(format!("{said}, {}", self.t(key)))
        };
        let mut steps = Vec::new();
        if walk > 0 {
            steps.push(step("minus", -1, "less"));
        }
        steps.push(text(said.clone(), TextSize::Small, "text").id("walk").wheel("walk"));
        if walk < LONGEST_WALK {
            steps.push(step("plus", 1, "more"));
        }
        line(2.0, steps)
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
            vec![bold_text(d.destination.clone(), TextSize::Medium, ink), text(how, TextSize::Small, color)];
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
        let whole = column_aligned(0.0, Align::Start, middle)
            .id(format!("departure:{key}"))
            .spoken(self.spoken(d))
            .details(self.details(d));
        let mut middle = vec![whole];
        middle.extend(self.choices(&subject));
        let mut parts = vec![badge, column(1.0, middle).grow(), bold_text(said, size, color).spoken("")];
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

    /// Returns the bell for a departure or a trip. It is on if there is a reminder, and its icon then shows
    /// what kind. `id` tells it apart from the other bells on the card.
    fn bell(&self, subject: &Subject, id: &str) -> Node {
        let set = self.kept.reminders.get(&subject.key);
        let sent = |reminder: &Reminder| reminder.receipts.first().map(|receipt| receipt.icon.clone());
        let icon = match set {
            None => "notifyOff".into(),
            Some(set) => sent(set).filter(|icon| !icon.is_empty()).unwrap_or_else(|| "notify".into()),
        };
        // The state says whether there is one.
        let spoken = format!("{}: {}, {}", self.t("notify"), subject.label, self.clock.time(subject.depart));
        let action = format!("bell:{}", subject.key);
        let chip = Kind::Chip { plain: false, label: String::new(), icon, on: set.is_some(), action };
        Node::from(chip).id(format!("bell:{id}")).spoken(spoken)
    }

    /// Returns the ways to be reminded, if the user is choosing a reminder for this.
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
                plain: false,
                label: taker.label.clone(),
                icon: taker.icon.clone(),
                on,
                action: action.clone(),
            };
            Node::from(chip).id(action)
        }));
        Some(wrapped_line(1.0, all).back("unchoose"))
    }

    // ── finding a stop ──

    fn field_id(&self) -> String {
        format!("search:{}", self.search.round)
    }

    fn field(&self, label: &str, placeholder: &str) -> Node {
        let field = TextField {
            label: self.t(label),
            placeholder: self.t(placeholder),
            action: "search".into(),
            edited: Some("typed".into()),
            ..TextField::default()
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
        let said = |text: String| small_text(text, "textSoft").id("found");
        match &self.search.found {
            Found::Nothing => vec![said(self.t("type_at_least_two_letters"))],
            Found::Coming => vec![said(self.t("searching"))],
            Found::Away => {
                let why = self.words.t("no_contact_with", &[("provider_name", self.source.name().into())]);
                vec![said(why).announce()]
            }
            Found::Stops(stops) => {
                let one = |(i, stop): (usize, &Stop)| {
                    let kinds = stop.modes.iter().filter_map(|mode| self.mode(*mode));
                    let kinds = kinds.collect::<Vec<_>>().join(", ");
                    let parts = [stop.locality.as_str(), &kinds];
                    let parts: Vec<_> = parts.into_iter().filter(|part| !part.is_empty()).collect();
                    row(&stop.name, parts.join("  ·  "), "mapMarker", &format!("stop:{i}"))
                };
                let fitting = stops.iter().enumerate().filter(|(_, stop)| fits(stop)).map(one);
                let fitting = first_said(fitting.collect());
                if fitting.is_empty() {
                    vec![said(self.t("no_matches")).announce()]
                } else {
                    vec![column(0.5, fitting)]
                }
            }
        }
    }

    fn mode(&self, mode: Mode) -> Option<String> {
        mode.name().map(|key| self.t(key))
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
            rows.push(wrapped_line(1.0, self.kept.recent.iter().enumerate().map(one).collect()));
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
            Outcome::Nothing | Outcome::Coming => {
                rows.push(text(self.t("searching_trips"), TextSize::Body, "textDim").id("why"));
                return rows;
            }
            Outcome::Away => self.words.t("no_contact_with", &[("provider_name", self.source.name().into())]),
            Outcome::Journeys(_) if self.trip.journeys(self.since).next().is_some() => {
                let journeys = self.trip.journeys(self.since).enumerate();
                let list = first_said(journeys.map(|(i, journey)| self.journey(i, journey)).collect());
                let list = column(3.0, list);
                rows.push(self.scrolled("journeys", list));
                return rows;
            }
            Outcome::Journeys(_) if self.trip.mode == trip::Mode::Arrive => self.t("no_trip_arrives_in_time"),
            Outcome::Journeys(_) => self.t("no_trips_found"),
        };
        rows.push(text(said, TextSize::Body, "textDim").id("why").announce());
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
            let day = capitalize(&self.t(if self.trip.tomorrow { "tomorrow" } else { "today" }));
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
                    bold_text(times, TextSize::Title, if left { "textFaint" } else { "yellow" }).grow(),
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
        let whole = column(1.0, parts).id(format!("journey:{i}"));
        let whole = whole.spoken(self.journey_spoken(j)).details(self.journey_details(j));
        let subject = self.journey_subject(j);
        let mut about = vec![whole];
        about.extend(self.choices(&subject));
        let mut parts = vec![column(1.0, about).grow()];
        if self.shows_trips && j.legs.iter().any(|leg| leg.shape.len() > 1) {
            let show = button(String::new(), "map", &format!("map:{}", j.dep)).id(format!("map:{i}"));
            let what = self.t("show_the_trip_on_the_map");
            parts.push(show.spoken(format!("{what}: {}", self.times_spoken(j))));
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

    fn times_spoken(&self, journey: &Journey) -> String {
        let (departs, arrives) = (self.clock.time(journey.dep), self.clock.time(journey.arr));
        self.words.t("to", &[("departs", departs.into()), ("arrives", arrives.into())])
    }

    /// Returns a journey's name for a screen reader. It has nothing that changes as time goes.
    fn journey_spoken(&self, journey: &Journey) -> String {
        join_filled(
            [self.times_spoken(journey), if journey.best { self.t("best") } else { String::new() }],
            ", ",
        )
    }

    fn journey_details(&self, journey: &Journey) -> String {
        let j = journey;
        let mut parts = vec![match self.leaves_in(j.dep) {
            _ if j.has_left(self.now) => self.t("departed"),
            minutes if minutes < -1 => self.t("won_t_make_it"),
            ..1 => self.t("go_now"),
            minutes @ ..=60 => self.count("leave_in_minutes", minutes),
            _ => self.leave_time(j),
        }];
        parts.extend([self.count("minutes", j.takes), self.changes_said(j.changes)]);
        parts.extend(rides(j).map(|leg| if leg.walk { self.t("walk") } else { leg.line.name.clone() }));
        join_filled(parts, ", ")
    }

    /// Returns the bottom row of the card, with the credits and how fresh the board is.
    fn footer(&self) -> Node {
        let mut parts = self.credits();
        let fetched = self.fetched();
        if !fetched.is_empty() {
            parts.push(line(0.0, Vec::new()).grow());
            parts.extend(fetched);
        }
        line(1.0, parts)
    }

    /// Returns the credits for the data, as the provider's terms require.
    fn credits(&self) -> Vec<Node> {
        let one = |(i, (said, link)): (usize, (&str, &str))| {
            let shown = text(said, TextSize::Tiny, "textFaint");
            if link.is_empty() { shown } else { pressable(shown, format!("credit:{i}"), said) }
        };
        self.source.credits().into_iter().enumerate().map(one).collect()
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

/// Returns the legs of a journey, without walks that take no time.
fn rides(journey: &Journey) -> impl Iterator<Item = &Leg> {
    journey.legs.iter().filter(|leg| !leg.walk || leg.dep != leg.arr)
}

/// Has a screen reader say the first of the results when they arrive.
fn first_said(mut results: Vec<Node>) -> Vec<Node> {
    if let Some(first) = results.first_mut() {
        first.announce = true;
    }
    results
}

/// Groups the words so that the keyboard stops at them once. The arrow keys move between them.
fn grouped(current: String, words: Node) -> Node {
    Kind::Group { current, arrows: None, children: vec![words] }.into()
}

fn chosen_text(said: String) -> Node {
    bold_text(said, TextSize::Small, "text")
}

/// Whether a colour is so light that it needs dark text on it.
fn is_light(hex: &str) -> bool {
    let part = |at| hex.get(at..at + 2).and_then(|two| u8::from_str_radix(two, 16).ok()).unwrap_or_default();
    let [red, green, blue] = [1, 3, 5].map(|at| f64::from(part(at)) / 255.0);
    0.2126 * red + 0.7152 * green + 0.0722 * blue > 0.55
}

/// Returns the id of the button that has this action.
fn id_of(nodes: &[Node], does: &str) -> Option<String> {
    nodes.iter().find_map(|node| match &node.kind {
        Kind::Chip { action, .. } | Kind::Press { action, .. } if action == does => node.id.clone(),
        _ => node.children().iter().find_map(|child| id_of(std::slice::from_ref(child), does)),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        board::{Board, Goal, Journey, journeys},
        source::{Service, built_in},
    };
    use ostrobar_pill::load_texts;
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
        unfolded: Option<Choice>,
    }

    fn sample() -> Json {
        serde_json::from_str(include_str!("../samples/sl.json")).unwrap_or_default()
    }

    fn pill(board: impl FnOnce(&mut Board)) -> Pill {
        let sl = built_in("sl");
        let mut given = sl.and_then(|sl| sl.read_board(&sample()["board"])).unwrap_or_default();
        given.departures.sort_by_key(|departure| departure.expected);
        board(&mut given);
        let mut table = Timetable::default();
        table.came(Some(given), false, NOW);
        let stop = Place::read(&json!({ "id": "9001", "name": "T-Centralen" }), Service::named("sl"));
        let mut kept = Kept::default();
        kept.take(stop, 5);
        let (trip, search) = (Trip::default(), Search::default());
        Pill { kept, page: Page::Board, table, trip, search, unfolded: None }
    }

    fn views(pill: &Pill, language: &str) -> [View; 2] {
        let surroundings =
            Surroundings { language: language.into(), locale: "sv_SE".into(), ..Surroundings::default() };
        let words = load_texts(&surroundings);
        let colors =
            json!({ "metro": "blue", "train": "purple", "tram": "yellow", "bus": "red", "ship": "aqua" });
        let mut settings = Settings::new();
        settings.insert("colors".into(), colors);
        let source = Service::named("sl");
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
            unfolded: pill.unfolded,
            back_to: None,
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

    /// Returns everything that a screen reader says for a node.
    fn said(node: &Node) -> Vec<String> {
        match (&node.spoken, &node.kind) {
            (Some(spoken), _) => [spoken.clone()].into_iter().chain(node.details.clone()).collect(),
            (None, Kind::Text { text, .. } | Kind::Chip { label: text, .. }) => vec![text.clone()],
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
        has("in 15 minutes, leave in 10 minutes");
        has("4 minutes late, track 3, Short trains");
        has("10 towards Kungsträdgården, in 5 minutes");
        has("13 towards Norsborg, Cancelled");
        has("The lift is out of order");
        has("Based on information from Trafiklab.se (SL)");
    }

    #[test]
    fn what_the_board_shows_is_said_and_its_choices_unfold_one_at_a_time() {
        let mut pill = pill(|_| {});
        let all = |pill: &Pill| said(&views(pill, "en")[1].root);
        let has = |pill: &Pill, words: &str| all(pill).iter().any(|said| said == words);
        assert!(has(&pill, "All lines") && has(&pill, "Walk to the stop: 5 minutes"), "{:#?}", all(&pill));
        assert!(!has(&pill, "Walk to the stop: 5 minutes, less"), "folded at first");
        pill.unfolded = Some(Choice::Walk);
        assert!(has(&pill, "Walk to the stop: 5 minutes, less"));
        pill.unfolded = Some(Choice::Lines);
        assert!(has(&pill, "Metro") && has(&pill, "13") && !has(&pill, "Walk to the stop: 5 minutes, less"));
        pill.kept.lines = vec!["13".into(), "999".into()];
        assert!(has(&pill, "Line 13, 999") && has(&pill, "999"), "one that's gone can be taken off");
        pill.kept.choose_kind(Mode::Metro);
        assert!(has(&pill, "Metro") && !has(&pill, "All lines"));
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
        let found = built_in("sl").and_then(|sl| sl.read_trip(&sample()["trip"])).unwrap_or_default();
        let found: Vec<Journey> = journeys(found, None, true, NOW);
        pill.trip.go(Destination { name: "Nacka".into(), goal: Goal::Stop("1".into()) }, NOW);
        assert!(pill.trip.start(NOW).is_some());
        pill.trip.came(1, Some(found), NOW);
        let all = said(&views(&pill, "en")[1].root);
        let trip = all.iter().find(|said| said.contains("1 change")).cloned().unwrap_or_default();
        assert!(
            ["28", "29"]
                .iter()
                .any(|n| { trip == format!("leave in 7 minutes, {n} minutes, 1 change, 14, walk, 474") }),
            "{all:#?}"
        );
        assert!(all.iter().any(|said| said == "T-Centralen  →  Nacka"));
    }

    #[test]
    fn it_wakes_as_a_minute_goes() {
        let pill = pill(|_| {});
        let words = load_texts(&Surroundings::default());
        let settings = Settings::new();
        let source = Service::named("sl");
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
                unfolded: pill.unfolded,
                back_to: None,
                shows_trips: false,
                since: NOW,
                now,
            };
            shown.changes(open).map(|at| at - now)
        };
        // The departure at 13:05:00 is next, and after it the one at 13:15:30.
        assert_eq!(changes(NOW, false), Some(1));
        assert_eq!(changes(NOW + 1, false), Some(MINUTE / 2));
        assert_eq!(changes(NOW + MINUTE, true), Some(1));
    }
}
