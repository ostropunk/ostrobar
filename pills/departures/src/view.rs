//! What the pill shows: the tab with the next departure that the user can catch, and the card.

use crate::{
    board::{Departure, Destination, Journey, Leg, Line, Stop, TransportMode},
    choices::{MAX_WALK_MINUTES, SavedChoices, SavedStop, directions_of_line, unique_lines},
    live_board::{FetchLimits, LiveBoard},
    provider::DepartureProvider,
    reminder::{Reminder, ReminderSubject},
    search::{SearchState, StopSearch},
    trip::{self, MoreStatus, SearchDirection, TripPlan, TripState},
};
use ostrobar_pill::{
    DateTimeFormat, Settings, Texts,
    elements::{
        TextField, bold_text, button, capitalize, chip, column, column_aligned, glyph, line, line_aligned,
        plain_chip, pressable, row, scrollable, small_wrapped_text, text, wrapped_line,
    },
    number_setting,
    texts::join_filled,
};
use ostrobar_protocol::{
    look::{Align, CardWidth, Color, TextSize},
    message::Receiver,
    node::{Kind, Node},
    view::{Style, View},
};
use std::collections::HashMap;

const MINUTE_MS: i64 = 60_000;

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
pub struct ViewData<'a> {
    pub texts: &'a Texts,
    pub date_time_format: DateTimeFormat,
    pub settings: &'a Settings,
    pub provider: DepartureProvider,
    pub choices: &'a SavedChoices,
    /// The stop that the board is at. None until a stop from this provider has been chosen.
    pub stop: Option<&'a SavedStop>,
    pub home_stop: Option<&'a SavedStop>,
    pub timetable: &'a LiveBoard,
    pub page: Page,
    pub search: &'a StopSearch,
    pub trip: &'a TripPlan,
    /// The key of the departure or trip that the user is choosing a reminder for.
    pub choosing_reminder_for: Option<&'a str>,
    /// The pills that can take a reminder.
    pub reminder_receivers: &'a [Receiver],
    /// Which choices are unfolded.
    pub unfolded_choice: Option<Choice>,
    /// The action of the button that gets the keyboard focus back.
    pub focus_action: Option<&'a str>,
    /// There is a pill that can show a trip on a map.
    pub can_show_map: bool,
    /// Departures that have left since this time are still on the card.
    pub shown_since: i64,
    pub now: i64,
}

impl ViewData<'_> {
    fn t(&self, key: &str) -> String {
        self.texts.t(key, &[])
    }

    fn text_with_count(&self, key: &str, count: i64) -> String {
        self.texts.t(key, &[("count", (count as f64).into())])
    }

    /// Returns the next departure that the user can still catch.
    fn next_departure(&self) -> Option<&Departure> {
        let departures = self.choices.chosen_departures(self.timetable.departures(), self.now);
        departures
            .filter(|departure| self.choices.can_catch(departure, self.now))
            .min_by_key(|departure| departure.expected)
    }

    /// Returns when something shown here changes by itself, because a minute has passed or a departure has
    /// left. `is_open` says whether the card is open too.
    pub fn next_change_at(&self, is_open: bool) -> Option<i64> {
        const HALF_MINUTE_MS: i64 = MINUTE_MS / 2;
        let departures = self.choices.chosen_departures(self.timetable.departures(), self.now);
        let next_departs_at = self.next_departure().map(|departure| departure.expected);
        departures
            .filter(|departure| !departure.is_off_board)
            .map(|departure| departure.expected)
            .filter(|time| is_open || Some(*time) == next_departs_at)
            .chain(self.trip.journeys_since(self.now).filter(|_| is_open).map(|journey| journey.departs_at))
            .map(|time| self.now + (time - self.now).rem_euclid(HALF_MINUTE_MS) + 1)
            .min()
    }

    /// Returns in how many minutes the user has to leave for something that departs at `departs_at`.
    fn minutes_until_leaving(&self, departs_at: i64) -> i64 {
        (departs_at - self.choices.walk_minutes * MINUTE_MS - self.now).div_euclid(MINUTE_MS)
    }

    // ── in words ──

    /// Returns "Now", "7 min", or the time if it is far away.
    fn countdown(&self, departs_at: i64) -> String {
        match (departs_at - self.now).div_euclid(MINUTE_MS) {
            ..1 => self.t("now"),
            minutes @ 1..60 => self.text_with_count("min_short", minutes),
            _ => self.date_time_format.time(departs_at),
        }
    }

    fn spoken_countdown(&self, departs_at: i64) -> String {
        match (departs_at - self.now).div_euclid(MINUTE_MS) {
            ..1 => self.t("spoken_now"),
            minutes @ 1..60 => self.text_with_count("in_minutes", minutes),
            _ => self.date_time_format.time(departs_at),
        }
    }

    fn platform_text(&self, departure: &Departure) -> String {
        let key = if departure.line.mode.is_rail() { "track" } else { "stand" };
        if departure.platform.is_empty() {
            return String::new();
        }
        self.texts.t(key, &[("platform", departure.platform.as_str().into())])
    }

    /// Returns a departure as a sentence, such as "40 towards Tumba, in 6 minutes, leave in 1 minute".
    fn spoken_departure(&self, departure: &Departure) -> String {
        let values = [
            ("line", departure.line.name.as_str().into()),
            ("destination", departure.destination.as_str().into()),
        ];
        let mut parts = vec![self.texts.t("towards", &values)];
        if departure.cancelled {
            parts.push(self.t("cancelled"));
        } else if departure.has_left(self.now) {
            parts.extend([self.t("departed"), self.date_time_format.time(departure.scheduled)]);
        } else {
            parts.push(self.spoken_countdown(departure.expected));
            if self.choices.walk_minutes > 0 {
                parts.push(match self.minutes_until_leaving(departure.expected) {
                    _ if !self.choices.can_catch(departure, self.now) => self.t("won_t_make_it"),
                    ..1 => self.t("go_now"),
                    minutes => self.text_with_count("leave_in_minutes", minutes),
                });
            }
        }
        join_filled(parts, ", ")
    }

    /// Returns the rest that there is to say about a departure: the time, the delay, the platform and any
    /// disruptions.
    fn spoken_details(&self, departure: &Departure) -> String {
        let mut parts = Vec::new();
        if !departure.cancelled && !departure.has_left(self.now) {
            parts.push(self.date_time_format.time(departure.scheduled));
            if departure.delay > 0 {
                parts.push(self.text_with_count("minutes_late", departure.delay));
            }
            parts.push(self.platform_text(departure));
        }
        parts.extend(departure.disruptions.iter().cloned());
        join_filled(parts, ", ")
    }

    // ── the tab ──

    pub fn tab(&self) -> View {
        let has_notes = self.timetable.board.as_ref().is_some_and(|board| !board.disruptions.is_empty());
        let is_outdated = self.timetable.is_stale(FetchLimits::new(self.settings), self.now)
            || self.timetable.has_run_out(self.now);
        let mut has_warning = has_notes || is_outdated;
        let mut parts = Vec::new();
        let spoken = if let Some(next) = self.next_departure() {
            has_warning |= !next.disruptions.is_empty();
            parts.extend([
                self.line_badge(&next.line),
                bold_text(next.destination.clone(), TextSize::Body, "text").extra(),
                text(self.countdown(next.expected), TextSize::Body, "yellow"),
            ]);
            // The walk is only shown when it is nearly time to leave, because the departure is what the user
            // looks for.
            let minutes_left = self.minutes_until_leaving(next.expected);
            if self.choices.walk_minutes > 0 && minutes_left < 3 {
                let (walk_text, color) = if minutes_left < 1 {
                    (self.t("go"), "error")
                } else {
                    (self.text_with_count("min_short", minutes_left), "yellow")
                };
                let walk_parts =
                    vec![glyph("walk", TextSize::Body, color), text(walk_text, TextSize::Body, color)];
                parts.push(line(0.5, walk_parts));
            }
            self.spoken_departure(next)
        } else {
            let reason = self.no_departures_reason();
            parts.push(text(reason.clone(), TextSize::Body, "textDim"));
            reason
        };
        if has_warning {
            parts.push(glyph("warning", TextSize::Body, "error"));
        }
        self.view(line(1.5, parts).spoken(spoken), None)
    }

    fn no_departures_reason(&self) -> String {
        let key = match () {
            () if self.stop.is_none() => "choose_a_stop",
            () if self.timetable.has_run_out(self.now) => {
                return self.text_with_fetch_time("updated");
            }
            () if self.timetable.board.is_some() => "no_more_departures",
            () if self.timetable.has_failed => {
                return self.no_contact_text();
            }
            () => "loading",
        };
        self.t(key)
    }

    // ── a line's look ──

    /// Returns a line's colour and the colour of the text on it. It is the colour that people know the line
    /// by, or else the provider's colour for it, or else the colour for its kind.
    fn line_colors(&self, line: &Line) -> (Color, Color) {
        let theme_colors = |name: &str| (Color::theme(name), Color::theme("textOnAccent"));
        if let Some(color_name) = &line.theme_color {
            return theme_colors(color_name);
        }
        let uses_line_colors = self.settings.get("lineColors").is_none_or(|setting| setting != "theme");
        if let Some(line_color) = line.color.as_ref().filter(|_| uses_line_colors) {
            let data_color = |hex: &str| Color::Data { data: hex.into() };
            let text_color = line.text_color.as_deref().unwrap_or(if is_light(line_color) {
                "#1a1a1a"
            } else {
                "#ffffff"
            });
            return (data_color(line_color), data_color(text_color));
        }
        let mode_key = match line.mode {
            TransportMode::Metro => "metro",
            TransportMode::Train => "train",
            TransportMode::Tram => "tram",
            TransportMode::Bus => "bus",
            TransportMode::Boat => "boat",
            TransportMode::Taxi | TransportMode::Other => "",
        };
        let mode_color = self.settings.get("colors").and_then(|mode_colors| mode_colors.get(mode_key));
        match mode_color.and_then(|color| color.as_str()) {
            Some(color) => theme_colors(color),
            None => (Color::theme("bgHigh"), Color::theme("text")),
        }
    }

    fn line_badge(&self, line: &Line) -> Node {
        self.colored_badge(line, self.line_colors(line))
    }

    fn colored_badge(&self, line: &Line, (fill_color, text_color): (Color, Color)) -> Node {
        let name_text = Kind::Text {
            text: format!(" {} ", line.name),
            size: TextSize::Body,
            color: Some(text_color),
            bold: true,
            wrap: false,
        };
        let badge = Kind::Frame {
            color: Some(fill_color),
            padding: 0.0,
            child: Box::new(Node::from(name_text).spoken("")),
        };
        badge.into()
    }

    // ── the card ──

    pub fn card(&self) -> View {
        let mut rows = Vec::new();
        if self.provider.plans_trips() {
            rows.push(self.page_chips());
        }
        rows.push(self.stop_heading());
        if self.shows_board() {
            rows.push(self.choice_headings(self.timetable.departures()));
        }
        rows.push(Kind::Separator.into());
        let (page_rows, usual_focus) = match self.page {
            Page::Board => (self.board_rows(), "stop".to_owned()),
            Page::Stop => (self.stop_page(), self.search_field_id()),
            Page::Trip if self.trip.destination.is_some() && self.search.is_empty() => {
                (self.trip_page(), "trip".into())
            }
            Page::Trip => (self.trip_page(), self.search_field_id()),
        };
        rows.extend(page_rows);
        let focus_id = self.focus_action.and_then(|action| find_id_by_action(&rows, action));
        let focus = if self.choosing_reminder_for.is_some() {
            "notify".into()
        } else {
            focus_id.unwrap_or(usual_focus)
        };
        rows.push(self.footer());
        self.view(column(2.0, rows), Some(&focus))
    }

    fn page_chips(&self) -> Node {
        let is_trip_page = self.page == Page::Trip;
        line(
            1.0,
            vec![
                chip(self.t("departures"), !is_trip_page, "page:board"),
                chip(self.t("trip"), is_trip_page, "page:trip"),
            ],
        )
    }

    /// Returns the row with the stop's name and the buttons for the stop.
    fn stop_heading(&self) -> Node {
        let make_button = |icon: &str, action: &str, key: &str| self.icon_button(icon, action, key);
        let mut parts = Vec::new();
        if let Some(stop) = self.stop {
            let spoken = self.texts.t("stop", &[("stop_name", stop.name.as_str().into())]);
            parts.push(bold_text(stop.name.clone(), TextSize::Title, "text").id("stop").spoken(spoken));
            let is_home = self.home_stop.is_some_and(|home_stop| home_stop.is_same_stop(stop));
            parts.push(if is_home {
                glyph("home", TextSize::Body, "yellow").id("home").spoken(self.t("your_home_stop")).announce()
            } else {
                make_button("home", "setHome", "make_this_your_home_stop").id("home")
            });
        } else {
            parts.push(bold_text(self.t("choose_a_stop"), TextSize::Title, "text").id("stop"));
        }
        parts.push(make_button("find", "find", "find_a_stop"));
        line(1.0, parts).id("heading")
    }

    /// Returns how fresh the board is, and a button to fetch it now. They are at the bottom of the card, out
    /// of the way.
    fn fetch_status(&self) -> Vec<Node> {
        if !self.shows_board() {
            return Vec::new();
        }
        let (status, color) = match (&self.timetable.board, self.timetable.has_failed) {
            (Some(_), true) => (self.text_with_fetch_time("offline"), "error"),
            (Some(_), false) if self.timetable.is_stale(FetchLimits::new(self.settings), self.now) => {
                (self.text_with_fetch_time("updated"), "error")
            }
            (Some(_), false) => (self.text_with_fetch_time("updated"), "textDim"),
            (None, true) => (self.t("no_connection"), "error"),
            (None, false) => (self.t("loading"), "textDim"),
        };
        vec![
            text(status, TextSize::Small, color).id("updated"),
            self.icon_button("refresh", "refresh", "fetch_now"),
        ]
    }

    fn text_with_fetch_time(&self, key: &str) -> String {
        self.texts.t(key, &[("time", self.date_time_format.time(self.timetable.fetched_at).into())])
    }

    /// Whether the card shows the board of a stop.
    fn shows_board(&self) -> bool {
        self.page == Page::Board && self.stop.is_some()
    }

    /// Returns a button with only an icon. `key` is the text that says what it does.
    fn icon_button(&self, icon: &str, action: &str, key: &str) -> Node {
        button(String::new(), icon, action).id(action).spoken(self.t(key))
    }

    fn board_rows(&self) -> Vec<Node> {
        if self.stop.is_none() || self.timetable.board.is_none() {
            return vec![text(self.no_departures_reason(), TextSize::Body, "textDim").id("why")];
        }
        let departures = self.timetable.departures();
        let mut rows = Vec::new();
        let mut key_counts: HashMap<String, usize> = HashMap::new();
        let departure_rows: Vec<_> = self
            .choices
            .chosen_departures(departures, self.shown_since)
            .map(|departure| {
                // Two departures can have the same key, so each also gets a number.
                let key = departure.key();
                let key_number = key_counts.entry(key.clone()).and_modify(|count| *count += 1).or_default();
                self.departure_row(departure, &format!("{key}|{key_number}"))
            })
            .collect();
        rows.push(if departure_rows.is_empty() {
            let is_known = !self.timetable.has_run_out(self.now);
            let reason =
                if is_known { self.t("no_more_departures_line") } else { self.no_departures_reason() };
            text(reason, TextSize::Body, "textDim").id("why")
        } else {
            self.scrollable("departures", Kind::Table { gap: 2.0, children: departure_rows }.into())
        });
        // Messages about the stop itself are below the board and not above it.
        let notes = self.timetable.board.as_ref().map_or(&[][..], |board| &board.disruptions);
        if !notes.is_empty() {
            let notes_text = notes.join("  ·  ");
            let note_parts = vec![
                glyph("warning", TextSize::Small, "warning"),
                small_wrapped_text(notes_text.clone(), "textSoft").grow(),
            ];
            rows.push(line(1.0, note_parts).id("notes").spoken(notes_text));
        }
        rows
    }

    fn scrollable(&self, id: &str, child: Node) -> Node {
        let rows = number_setting(self.settings, "rows", 6..=40) as u16;
        scrollable(rows, child).id(id)
    }

    // ── what's on the board ──

    /// Returns the headings for the lines, the direction and the walk. Each one unfolds its choices.
    fn choice_headings(&self, departures: &[Departure]) -> Node {
        let choices = self.choices;
        let lines_heading = match choices.mode.and_then(|mode| self.mode_name(mode)) {
            Some(mode_name) => (None, capitalize(&mode_name)),
            None if choices.lines.is_empty() => (None, self.t("all_lines")),
            None => (Some(self.t("line")), choices.lines.join(", ")),
        };
        let mut parts = vec![self.choice_heading(Choice::Lines, lines_heading)];
        let directions =
            choices.only_chosen_line().map(|line| directions_of_line(line, departures)).unwrap_or_default();
        if directions.len() > 1 {
            let chosen_direction = directions.iter().find(|(number, _)| *number == choices.direction);
            let direction_heading = match chosen_direction {
                Some((_, name)) => (Some(self.t("towards_label")), (*name).into()),
                None => (None, self.t("both_ways")),
            };
            parts.push(self.choice_heading(Choice::Direction, direction_heading));
        }
        let walk_parts = vec![
            glyph("walk", TextSize::Small, "textDim"),
            choice_text(self.text_with_count("min_short", choices.walk_minutes)),
        ];
        let spoken_walk = self.text_with_count("walk_to_the_stop_minutes", choices.walk_minutes);
        parts.push(self.folding_heading(Choice::Walk, walk_parts, spoken_walk).wheel("walk"));
        let mut rows = vec![line(2.0, parts)];
        rows.extend(match self.unfolded_choice {
            Some(Choice::Lines) => Some(self.line_chips(departures)),
            Some(Choice::Direction) if directions.len() > 1 => {
                let direction_chip = |direction: u32, name: String| {
                    plain_chip(name, choices.direction == direction, format!("direction:{direction}"))
                };
                let mut chips = vec![direction_chip(0, self.t("both_ways"))];
                chips.extend(
                    directions.iter().map(|(direction, name)| direction_chip(*direction, (*name).into())),
                );
                Some(keyboard_group(format!("direction:{}", choices.direction), wrapped_line(0.5, chips)))
            }
            Some(Choice::Walk) => Some(self.walk_buttons()),
            _ => None,
        });
        let is_unfolded = rows.len() > 1;
        // This part has the same id whether the choices are unfolded or not, so that what is below it isn't
        // made again.
        let section = column(2.0, rows).id("chosen");
        // Esc folds the choices, also when the keyboard focus is on a heading.
        if is_unfolded { section.on_escape("fold") } else { section }
    }

    /// Returns a heading such as "Line 4 ⌄".
    fn choice_heading(&self, choice: Choice, (label, value): (Option<String>, String)) -> Node {
        let spoken = label.iter().chain([&value]).cloned().collect::<Vec<_>>().join(" ");
        let mut parts: Vec<_> =
            label.map(|label| text(label, TextSize::Small, "textDim")).into_iter().collect();
        parts.push(choice_text(value));
        self.folding_heading(choice, parts, spoken)
    }

    fn folding_heading(&self, choice: Choice, mut parts: Vec<Node>, spoken: String) -> Node {
        let icon = if self.unfolded_choice == Some(choice) { "chevronUp" } else { "chevronDown" };
        parts.push(glyph(icon, TextSize::Tiny, "textDim"));
        pressable(line(1.0, parts), choice.action(), spoken)
    }

    /// Returns the choices for the lines: all of them, all of one kind, or single lines.
    fn line_chips(&self, departures: &[Departure]) -> Node {
        let choices = self.choices;
        let line_chip = |name: &str| {
            plain_chip(name, choices.lines.iter().any(|chosen| chosen == name), format!("line:{name}"))
        };
        let available_lines = unique_lines(departures);
        let all_chip = plain_chip(self.t("all"), choices.mode.is_none() && choices.lines.is_empty(), "lines");
        // These lines are chosen, but no departures have them right now. They are listed so that the user can
        // remove them.
        let unavailable_names =
            choices.lines.iter().filter(|name| !available_lines.iter().any(|line| line.name == **name));
        let mut first_chips = vec![all_chip];
        first_chips.extend(unavailable_names.map(|name| line_chip(name)));
        let lines_by_mode: Vec<_> = available_lines.chunk_by(|a, b| a.mode == b.mode).collect();
        if let [lines] = lines_by_mode.as_slice() {
            first_chips.extend(lines.iter().map(|line| line_chip(&line.name)));
            return keyboard_group("lines".into(), wrapped_line(0.5, first_chips));
        }
        let mode_row = |lines: &&[&Line]| {
            let mode = lines[0].mode;
            let name = match mode.name() {
                Some(name) => plain_chip(
                    capitalize(&self.t(name)),
                    choices.mode == Some(mode),
                    format!("transportMode:{name}"),
                ),
                None => text("", TextSize::Small, "textSoft"),
            };
            let chips = wrapped_line(0.5, lines.iter().map(|line| line_chip(&line.name)).collect());
            line_aligned(1.0, Align::Start, vec![name, chips.grow()])
        };
        let table = Kind::Table { gap: 0.5, children: lines_by_mode.iter().map(mode_row).collect() };
        keyboard_group("lines".into(), column(0.5, vec![wrapped_line(0.5, first_chips), table.into()]))
    }

    fn walk_buttons(&self) -> Node {
        let walk_minutes = self.choices.walk_minutes;
        let spoken_walk = self.text_with_count("walk_to_the_stop_minutes", walk_minutes);
        let step_button = |icon: &str, minutes: i64, key: &str| {
            let action = format!("walk:{minutes}");
            button(String::new(), icon, &action).id(action).spoken(format!("{spoken_walk}, {}", self.t(key)))
        };
        let mut parts = Vec::new();
        if walk_minutes > 0 {
            parts.push(step_button("minus", -1, "less"));
        }
        parts.push(text(spoken_walk.clone(), TextSize::Small, "text").id("walk").wheel("walk"));
        if walk_minutes < MAX_WALK_MINUTES {
            parts.push(step_button("plus", 1, "more"));
        }
        line(2.0, parts)
    }

    fn departure_row(&self, departure: &Departure, key: &str) -> Node {
        let can_catch = self.choices.can_catch(departure, self.now);
        let has_left = departure.has_left(self.now);
        let mut details = if departure.cancelled {
            self.t("cancelled")
        } else {
            self.date_time_format.time(departure.scheduled)
        };
        if !departure.cancelled {
            if departure.delay != 0 {
                let sign = if departure.delay > 0 { "+" } else { "−" };
                details =
                    format!("{details}  {sign}{}", self.text_with_count("min_short", departure.delay.abs()));
            }
            if !departure.platform.is_empty() {
                details = format!("{details}  ·  {}", self.platform_text(departure));
            }
        }
        let (main_color, details_color) = match () {
            () if has_left => ("textFaint", "textFaint"),
            () if departure.cancelled || departure.delay > 1 => {
                (if can_catch { "text" } else { "textDim" }, "error")
            }
            () => (if can_catch { "text" } else { "textDim" }, "textDim"),
        };
        let subject = self.departure_subject(departure);
        let mut description_parts = vec![
            bold_text(departure.destination.clone(), TextSize::Medium, main_color),
            text(details, TextSize::Small, details_color),
        ];
        if !departure.disruptions.is_empty() && !has_left {
            description_parts.push(text(departure.disruptions.join(" · "), TextSize::Tiny, "error"));
        }
        let (time_text, time_size, time_color) = match () {
            () if departure.cancelled => ("–".into(), TextSize::Title, main_color),
            () if has_left => (self.t("departed"), TextSize::Body, main_color),
            () => (
                self.countdown(departure.expected),
                TextSize::Title,
                if can_catch { "yellow" } else { main_color },
            ),
        };
        let badge = if has_left {
            self.colored_badge(&departure.line, (Color::theme("bgHigh"), Color::theme("textFaint")))
        } else {
            self.line_badge(&departure.line)
        };
        let description = column_aligned(0.0, Align::Start, description_parts)
            .id(format!("departure:{key}"))
            .spoken(self.spoken_departure(departure))
            .spoken_details(self.spoken_details(departure));
        let mut middle_parts = vec![description];
        middle_parts.extend(self.reminder_choices(&subject));
        let mut parts = vec![
            badge,
            column(1.0, middle_parts).grow(),
            bold_text(time_text, time_size, time_color).spoken(""),
        ];
        if can_catch || self.choices.reminders.get(&subject.key).is_some() {
            parts.push(self.reminder_button(&subject, key));
        }
        line(2.0, parts)
    }

    pub fn departure_subject(&self, departure: &Departure) -> ReminderSubject {
        let values = [
            ("line", departure.line.name.as_str().into()),
            ("destination", departure.destination.as_str().into()),
        ];
        ReminderSubject {
            key: departure.key(),
            departs_at: departure.expected,
            label: self.texts.t("towards", &values),
        }
    }

    pub fn journey_subject(&self, journey: &Journey) -> ReminderSubject {
        let destination_name =
            self.trip.destination.as_ref().map_or("", |destination| destination.name.as_str());
        let label = self.texts.t("trip_to", &[("trip_dest", destination_name.into())]);
        ReminderSubject { key: self.trip.journey_key(journey), departs_at: journey.departs_at, label }
    }

    // ── a reminder ──

    /// Returns the bell for a departure or a trip. It is on if there is a reminder, and its icon then shows
    /// what kind. `id` tells it apart from the other bells on the card.
    fn reminder_button(&self, subject: &ReminderSubject, button_id: &str) -> Node {
        let reminder = self.choices.reminders.get(&subject.key);
        let receiver_icon =
            |reminder: &Reminder| reminder.receipts.first().map(|receipt| receipt.icon.clone());
        let icon = match reminder {
            None => "notifyOff".into(),
            Some(reminder) => {
                receiver_icon(reminder).filter(|icon| !icon.is_empty()).unwrap_or_else(|| "notify".into())
            }
        };
        // The state says whether there is one.
        let spoken = format!(
            "{}: {}, {}",
            self.t("notification"),
            subject.label,
            self.date_time_format.time(subject.departs_at)
        );
        let action = format!("bell:{}", subject.key);
        let chip = Kind::Chip { plain: false, label: String::new(), icon, on: reminder.is_some(), action };
        Node::from(chip).id(format!("bell:{button_id}")).spoken(spoken)
    }

    /// Returns the ways to be reminded, if the user is choosing a reminder for this.
    fn reminder_choices(&self, subject: &ReminderSubject) -> Option<Node> {
        if self.choosing_reminder_for != Some(subject.key.as_str()) {
            return None;
        }
        let receipts =
            self.choices.reminders.get(&subject.key).map_or(&[][..], |reminder| &reminder.receipts);
        let mut buttons = vec![button(self.t("notification"), "notify", "notify").id("notify")];
        buttons.extend(self.reminder_receivers.iter().map(|receiver| {
            let action = format!("send:{}", receiver.id);
            let is_sent = receipts.iter().any(|receipt| receipt.to == receiver.id);
            let chip = Kind::Chip {
                plain: false,
                label: receiver.label.clone(),
                icon: receiver.icon.clone(),
                on: is_sent,
                action: action.clone(),
            };
            Node::from(chip).id(action)
        }));
        Some(wrapped_line(1.0, buttons).on_escape("unchoose"))
    }

    // ── finding a stop ──

    fn search_field_id(&self) -> String {
        format!("search:{}", self.search.clear_count)
    }

    fn search_field(&self, label: &str, placeholder: &str) -> Node {
        let field = TextField {
            label: self.t(label),
            placeholder: self.t(placeholder),
            action: "search".into(),
            edited: Some("typed".into()),
            ..TextField::default()
        };
        Node::from(field).id(self.search_field_id())
    }

    fn stop_page(&self) -> Vec<Node> {
        let mut rows = vec![self.search_field("find_a_stop", "change_stop_search")];
        let is_other_stop =
            |home_stop: &&SavedStop| self.stop.is_none_or(|stop| !home_stop.is_same_stop(stop));
        if let Some(home_stop) = self.home_stop.filter(is_other_stop).filter(|_| self.search.is_empty()) {
            rows.push(row(&home_stop.name, self.t("home_stop_detail"), "home", "goHome"));
        }
        rows.extend(self.search_results(Stop::has_departures));
        rows
    }

    fn search_results(&self, is_match: impl Fn(&Stop) -> bool) -> Vec<Node> {
        let message = |text: String| small_wrapped_text(text, "textSoft").id("found");
        match &self.search.state {
            SearchState::TooShort => vec![message(self.t("type_at_least_two_letters"))],
            SearchState::Searching => vec![message(self.t("searching"))],
            SearchState::Failed => {
                let reason = self.no_contact_text();
                vec![message(reason).announce()]
            }
            SearchState::Found(stops) => {
                let stop_row = |(i, stop): (usize, &Stop)| {
                    let mode_names = stop.modes.iter().filter_map(|mode| self.mode_name(*mode));
                    let modes_text = mode_names.collect::<Vec<_>>().join(", ");
                    let details = [stop.locality.as_str(), &modes_text];
                    let details: Vec<_> = details.into_iter().filter(|part| !part.is_empty()).collect();
                    row(&stop.name, details.join("  ·  "), "mapMarker", &format!("stop:{i}"))
                };
                let stop_rows = stops.iter().enumerate().filter(|(_, stop)| is_match(stop)).map(stop_row);
                let stop_rows = announce_first(stop_rows.collect());
                if stop_rows.is_empty() {
                    vec![message(self.t("no_matches")).announce()]
                } else {
                    vec![column(0.5, stop_rows)]
                }
            }
        }
    }

    fn mode_name(&self, mode: TransportMode) -> Option<String> {
        mode.name().map(|key| self.t(key))
    }

    // ── the trip ──

    fn trip_page(&self) -> Vec<Node> {
        if self.stop.is_none() {
            return vec![text(self.no_departures_reason(), TextSize::Body, "textDim").id("why")];
        }
        let mut rows = vec![self.search_field("trip", "to_search_stop")];
        if !self.search.is_empty() {
            rows.extend(self.search_results(|_| true));
            return rows;
        }
        if !self.choices.recent.is_empty() {
            let recent_chip = |(i, destination): (usize, &Destination)| {
                chip(
                    destination.name.clone(),
                    self.trip.destination.as_ref() == Some(destination),
                    format!("recent:{i}"),
                )
            };
            rows.push(wrapped_line(1.0, self.choices.recent.iter().enumerate().map(recent_chip).collect()));
        }
        rows.push(self.time_row());
        let Some(destination) = &self.trip.destination else {
            rows.push(text(self.t("search_for_a_stop_to_travel"), TextSize::Body, "textDim").id("why"));
            return rows;
        };
        let mut summary_parts =
            vec![format!("{}  →  {}", self.stop.map_or("", |stop| stop.name.as_str()), destination.name)];
        if let Some(trip_time) = self.trip.chosen_time(self.now) {
            let key = if trip_time.is_arrival { "arrive_by" } else { "leave_at" };
            summary_parts.push(
                self.texts.t(key, &[("time", self.date_time_format.time(trip_time.wanted_time).into())]),
            );
            if self.trip.is_tomorrow {
                summary_parts.push(self.t("tomorrow"));
            }
        }
        rows.push(text(summary_parts.join("  ·  "), TextSize::Body, "textDim").id("trip"));
        let problem = match &self.trip.state {
            TripState::NotAsked | TripState::Searching => {
                rows.push(text(self.t("searching_trips"), TextSize::Body, "textDim").id("why"));
                return rows;
            }
            TripState::Failed => self.no_contact_text(),
            TripState::Journeys(_) if self.trip.journeys_since(self.shown_since).next().is_some() => {
                let mut journey_rows = self.journey_rows();
                // The buttons are where the new journeys will be. A trip from now has none before it.
                if self.trip.time_mode != trip::TimeMode::Now {
                    journey_rows.insert(0, self.more_journeys_row(SearchDirection::Earlier));
                }
                journey_rows.push(self.more_journeys_row(SearchDirection::Later));
                let journey_list = column(3.0, journey_rows);
                rows.push(self.scrollable("journeys", journey_list));
                return rows;
            }
            TripState::Journeys(_) if self.trip.time_mode == trip::TimeMode::Arrive => {
                self.t("no_trip_arrives_in_time")
            }
            TripState::Journeys(_) => self.t("no_trips_found"),
        };
        rows.push(text(problem, TextSize::Body, "textDim").id("why").announce());
        rows
    }

    /// Returns the journeys. Each row has an id of its own, so that the keyboard stays on the same journey when
    /// others are put in before it.
    fn journey_rows(&self) -> Vec<Node> {
        let mut departures_before = Vec::new();
        let mut rows = Vec::new();
        for journey in self.trip.journeys_since(self.shown_since) {
            // Several can depart at the same time.
            let same_time_count =
                departures_before.iter().filter(|time| **time == journey.departs_at).count();
            departures_before.push(journey.departs_at);
            let is_announced =
                same_time_count == 0 && self.trip.announced_departure == Some(journey.departs_at);
            rows.push(self.journey_row(
                &format!("{}.{same_time_count}", journey.departs_at),
                journey,
                is_announced,
            ));
        }
        rows
    }

    /// Returns the button for earlier or later journeys, with how the search went beside it.
    fn more_journeys_row(&self, direction: SearchDirection) -> Node {
        let (action, label_key) = match direction {
            SearchDirection::Earlier => ("earlier", "earlier_trips"),
            SearchDirection::Later => ("later", "later_trips"),
        };
        let status = self.trip.more_status(direction).map(|status| match status {
            MoreStatus::Searching => self.t("searching_trips"),
            MoreStatus::NoneFound => self.t("no_trips_found"),
            MoreStatus::Failed => self.no_contact_text(),
        });
        let mut parts = vec![button(self.t(label_key), "", action).id(action)];
        parts.extend(status.map(|status| text(status, TextSize::Body, "textDim").announce()));
        line(2.0, parts).id(format!("{action} row"))
    }

    fn time_row(&self) -> Node {
        use trip::TimeMode::{Arrive, Leave, Now};
        let mode = self.trip.time_mode;
        let mut parts = vec![
            chip(self.t("now"), mode == Now, "timeMode:now"),
            chip(self.t("leave_choice"), mode == Leave, "timeMode:leave"),
            chip(self.t("arrive"), mode == Arrive, "timeMode:arrive"),
        ];
        if mode != Now {
            let day_label = capitalize(&self.t(if self.trip.is_tomorrow { "tomorrow" } else { "today" }));
            let label = self.t(if mode == Leave { "leave_choice" } else { "arrive" });
            let time_field =
                Kind::TimeField { label, minutes: self.trip.time_minutes, action: "time".into() };
            parts.extend([button(day_label, "", "day").id("day"), Node::from(time_field).id("time")]);
        }
        line(1.0, parts).id("when")
    }

    fn journey_row(&self, row_id: &str, journey: &Journey, is_announced: bool) -> Node {
        let mut summary = format!(
            "{} · {}",
            self.text_with_count("min_short", journey.duration_minutes),
            self.changes_text(journey.change_count)
        );
        if let Some(day) = self.other_day(journey) {
            summary = format!("{day}  ·  {summary}");
        }
        if journey.is_best {
            summary = format!("★ {}  ·  {summary}", self.t("best"));
        }
        let times = format!(
            "{}  →  {}",
            self.date_time_format.time(journey.departs_at),
            self.date_time_format.time(journey.arrives_at)
        );
        let has_left = journey.has_left(self.now);
        let (leave_text, leave_color) = match self.minutes_until_leaving(journey.departs_at) {
            _ if has_left => (self.t("departed"), "textFaint"),
            minutes if minutes < -1 => (self.t("won_t_make_it"), "textDim"),
            ..1 => (self.t("go_now"), "error"),
            minutes @ ..=60 => {
                (self.texts.t("leave_in_min", &[("leave_in", (minutes as f64).into())]), "textDim")
            }
            _ => (self.leave_time_text(journey), "textDim"),
        };
        let mut leg_nodes = Vec::new();
        for leg in visible_legs(journey) {
            if !leg_nodes.is_empty() {
                leg_nodes.push(text("›", TextSize::Body, "textDim"));
            }
            leg_nodes.push(if leg.is_without_transit {
                glyph("walk", TextSize::Body, "textDim")
            } else {
                self.line_badge(&leg.line)
            });
        }
        let description_lines = vec![
            line(
                2.0,
                vec![
                    bold_text(times, TextSize::Title, if has_left { "textFaint" } else { "yellow" }).grow(),
                    text(
                        summary,
                        TextSize::Body,
                        match () {
                            () if has_left => "textFaint",
                            () if journey.is_best => "yellow",
                            () => "textDim",
                        },
                    ),
                ],
            ),
            line(2.0, vec![line(1.0, leg_nodes).grow(), text(leave_text, TextSize::Small, leave_color)]),
        ];
        let description = column(1.0, description_lines).id(format!("journey:{row_id}"));
        let mut description = description
            .spoken(self.spoken_journey(journey))
            .spoken_details(self.spoken_journey_details(journey));
        description.announce = is_announced;
        let subject = self.journey_subject(journey);
        let mut middle_parts = vec![description];
        middle_parts.extend(self.reminder_choices(&subject));
        let mut parts = vec![column(1.0, middle_parts).grow()];
        if self.can_show_map && journey.legs.iter().any(|leg| leg.shape.len() > 1) {
            let map_button = button(String::new(), "map", &format!("map:{}", journey.departs_at))
                .id(format!("map:{row_id}"));
            let map_text = self.t("show_the_trip_on_the_map");
            parts.push(map_button.spoken(format!("{map_text}: {}", self.spoken_times(journey))));
        }
        if !has_left || self.choices.reminders.get(&subject.key).is_some() {
            parts.push(self.reminder_button(&subject, &format!("journey:{row_id}")));
        }
        line(1.0, parts).id(format!("trip:{row_id}"))
    }

    /// Returns the day that the journey starts on, if it isn't today.
    fn other_day(&self, journey: &Journey) -> Option<String> {
        let day = self.date_time_format.weekday_and_day(journey.departs_at);
        (day != self.date_time_format.weekday_and_day(self.now)).then_some(day)
    }

    fn no_contact_text(&self) -> String {
        self.texts.t("no_contact_with", &[("provider_name", self.provider.name().into())])
    }

    fn leave_time_text(&self, journey: &Journey) -> String {
        let time = self.date_time_format.time(journey.departs_at - self.choices.walk_minutes * MINUTE_MS);
        self.texts.t("leave", &[("time", time.into())])
    }

    fn changes_text(&self, change_count: usize) -> String {
        if change_count == 0 {
            self.t("direct")
        } else {
            self.text_with_count("changes", change_count as i64)
        }
    }

    fn spoken_times(&self, journey: &Journey) -> String {
        let (departs, arrives) =
            (self.date_time_format.time(journey.departs_at), self.date_time_format.time(journey.arrives_at));
        self.texts.t("departs_to_arrives", &[("departs", departs.into()), ("arrives", arrives.into())])
    }

    /// Returns a journey's name for a screen reader. It has nothing that changes as time goes.
    fn spoken_journey(&self, journey: &Journey) -> String {
        join_filled(
            [self.spoken_times(journey), if journey.is_best { self.t("best") } else { String::new() }],
            ", ",
        )
    }

    fn spoken_journey_details(&self, journey: &Journey) -> String {
        let mut parts = vec![match self.minutes_until_leaving(journey.departs_at) {
            _ if journey.has_left(self.now) => self.t("departed"),
            minutes if minutes < -1 => self.t("won_t_make_it"),
            ..1 => self.t("go_now"),
            minutes @ ..=60 => self.text_with_count("leave_in_minutes", minutes),
            _ => self.leave_time_text(journey),
        }];
        parts.extend(self.other_day(journey));
        parts.extend([
            self.text_with_count("minutes", journey.duration_minutes),
            self.changes_text(journey.change_count),
        ]);
        parts.extend(
            visible_legs(journey)
                .map(|leg| if leg.is_without_transit { self.t("walk") } else { leg.line.name.clone() }),
        );
        join_filled(parts, ", ")
    }

    /// Returns the bottom row of the card, with the credits and how fresh the board is.
    fn footer(&self) -> Node {
        let mut parts = self.credit_nodes();
        let fetch_status = self.fetch_status();
        if !fetch_status.is_empty() {
            parts.push(line(0.0, Vec::new()).grow());
            parts.extend(fetch_status);
        }
        line(1.0, parts)
    }

    /// Returns the credits for the data, as the provider's terms require.
    fn credit_nodes(&self) -> Vec<Node> {
        let credit_node = |(i, (credit, address)): (usize, (&str, &str))| {
            let credit_text = text(credit, TextSize::Tiny, "textFaint");
            if address.is_empty() {
                credit_text
            } else {
                pressable(credit_text, format!("credit:{i}"), credit)
            }
        };
        self.provider.credits().into_iter().enumerate().map(credit_node).collect()
    }

    fn view(&self, root: Node, focus: Option<&str>) -> View {
        View {
            root,
            title: self.t("pill_name"),
            width: CardWidth::M,
            style: Style::Card,
            focus: focus.map(Into::into),
        }
    }
}

/// Returns the legs of a journey, without walks that take no time.
fn visible_legs(journey: &Journey) -> impl Iterator<Item = &Leg> {
    journey.legs.iter().filter(|leg| !leg.is_without_transit || leg.departs_at != leg.arrives_at)
}

/// Has a screen reader say the first of the results when they arrive.
fn announce_first(mut results: Vec<Node>) -> Vec<Node> {
    if let Some(first) = results.first_mut() {
        first.announce = true;
    }
    results
}

/// Groups the words so that the keyboard stops at them once. The arrow keys move between them.
fn keyboard_group(current: String, child: Node) -> Node {
    Kind::Group { current, arrow_action: None, children: vec![child] }.into()
}

fn choice_text(content: String) -> Node {
    bold_text(content, TextSize::Small, "text")
}

/// Whether a colour is so light that it needs dark text on it.
fn is_light(hex: &str) -> bool {
    let color_part = |start| {
        hex.get(start..start + 2).and_then(|digits| u8::from_str_radix(digits, 16).ok()).unwrap_or_default()
    };
    let [red, green, blue] = [1, 3, 5].map(|start| f64::from(color_part(start)) / 255.0);
    0.2126 * red + 0.7152 * green + 0.0722 * blue > 0.55
}

/// Returns the id of the button that has this action.
fn find_id_by_action(nodes: &[Node], wanted_action: &str) -> Option<String> {
    nodes.iter().find_map(|node| match &node.kind {
        Kind::Chip { action, .. } | Kind::Press { action, .. } if action == wanted_action => node.id.clone(),
        _ => node
            .children()
            .iter()
            .find_map(|child| find_id_by_action(std::slice::from_ref(child), wanted_action)),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        board::{DepartureBoard, Goal, Journey, build_journeys},
        provider::{DepartureProvider, built_in_provider},
    };
    use ostrobar_pill::load_texts;
    use ostrobar_protocol::{check, message::Surroundings};
    use serde_json::{Value as Json, json};

    /// 2026-12-17 12:00 UTC.
    const NOW_MS: i64 = 1_797_508_800_000;

    struct TestPill {
        choices: SavedChoices,
        page: Page,
        timetable: LiveBoard,
        trip: TripPlan,
        search: StopSearch,
        unfolded_choice: Option<Choice>,
    }

    fn sample() -> Json {
        serde_json::from_str(include_str!("../samples/sl.json")).unwrap_or_default()
    }

    fn test_pill(change_board: impl FnOnce(&mut DepartureBoard)) -> TestPill {
        let sl = built_in_provider("sl");
        let mut sample_board = sl.and_then(|sl| sl.read_board(&sample()["board"])).unwrap_or_default();
        sample_board.departures.sort_by_key(|departure| departure.expected);
        change_board(&mut sample_board);
        let mut timetable = LiveBoard::default();
        timetable.handle_board(Some(sample_board), false, NOW_MS);
        let stop = SavedStop::from_setting(
            &json!({ "id": "9999", "name": "Testby C" }),
            DepartureProvider::from_id("sl"),
        );
        let mut choices = SavedChoices::default();
        choices.apply_settings(stop, 5);
        let (trip, search) = (TripPlan::default(), StopSearch::default());
        TestPill { choices, page: Page::Board, timetable, trip, search, unfolded_choice: None }
    }

    fn views(pill: &TestPill, language: &str) -> [View; 2] {
        let surroundings =
            Surroundings { language: language.into(), locale: "sv_SE".into(), ..Surroundings::default() };
        let texts = load_texts(&surroundings);
        let colors =
            json!({ "metro": "blue", "train": "purple", "tram": "yellow", "bus": "red", "boat": "aqua" });
        let mut settings = Settings::new();
        settings.insert("colors".into(), colors);
        let provider = DepartureProvider::from_id("sl");
        let view_data = ViewData {
            texts: &texts,
            date_time_format: DateTimeFormat::new(&surroundings, &settings),
            settings: &settings,
            provider,
            choices: &pill.choices,
            stop: pill.choices.stop.as_ref(),
            home_stop: pill.choices.stop.as_ref(),
            timetable: &pill.timetable,
            page: pill.page,
            search: &pill.search,
            trip: &pill.trip,
            choosing_reminder_for: None,
            reminder_receivers: &[],
            unfolded_choice: pill.unfolded_choice,
            focus_action: None,
            can_show_map: false,
            shown_since: NOW_MS,
            now: NOW_MS,
        };
        let views = [view_data.tab(), view_data.card()];
        for view in &views {
            assert_eq!(check::check_view(view), check::Report::default());
        }
        views
    }

    /// Returns everything that a screen reader says for a node.
    fn spoken_texts(node: &Node) -> Vec<String> {
        match (&node.spoken, &node.kind) {
            (Some(spoken), _) => [spoken.clone()].into_iter().chain(node.spoken_details.clone()).collect(),
            (None, Kind::Text { text, .. } | Kind::Chip { label: text, .. }) => vec![text.clone()],
            _ => node.children().iter().flat_map(spoken_texts).collect(),
        }
    }

    #[test]
    fn the_tab_says_the_next_one_that_can_be_caught() {
        let [tab, _] = views(&test_pill(|_| {}), "en");
        assert!(tab.root.is_read_as_one() && tab.root.has_extra_part());
        assert_eq!(spoken_texts(&tab.root), ["11 towards Fantasiparken, in 5 minutes, go now"]);
        let empty_pill = test_pill(|board| board.departures.clear());
        assert_eq!(spoken_texts(&views(&empty_pill, "en")[0].root), ["no more departures"]);
    }

    #[test]
    fn a_departure_is_said_in_whole_words() {
        let [_, card] = views(&test_pill(|_| {}), "en");
        let spoken = spoken_texts(&card.root);
        let assert_spoken = |expected: &str| {
            assert!(spoken.iter().any(|text| text.contains(expected)), "{expected}: {spoken:#?}")
        };
        assert_spoken("in 15 minutes, leave in 10 minutes");
        assert_spoken("4 minutes late, track 3, Short trains");
        assert_spoken("11 towards Fantasiparken, in 5 minutes");
        assert_spoken("14 towards Testborg, Cancelled");
        assert_spoken("The lift is out of order");
        assert_spoken("Based on information from Trafiklab.se (SL)");
    }

    #[test]
    fn what_the_board_shows_is_said_and_its_choices_unfold_one_at_a_time() {
        let mut pill = test_pill(|_| {});
        let spoken = |pill: &TestPill| spoken_texts(&views(pill, "en")[1].root);
        let is_spoken = |pill: &TestPill, expected: &str| spoken(pill).iter().any(|text| text == expected);
        assert!(
            is_spoken(&pill, "All lines") && is_spoken(&pill, "Walk to the stop: 5 minutes"),
            "{:#?}",
            spoken(&pill)
        );
        assert!(!is_spoken(&pill, "Walk to the stop: 5 minutes, less"), "folded at first");
        pill.unfolded_choice = Some(Choice::Walk);
        assert!(is_spoken(&pill, "Walk to the stop: 5 minutes, less"));
        pill.unfolded_choice = Some(Choice::Lines);
        assert!(
            is_spoken(&pill, "Metro")
                && is_spoken(&pill, "14")
                && !is_spoken(&pill, "Walk to the stop: 5 minutes, less")
        );
        pill.choices.lines = vec!["14".into(), "999".into()];
        assert!(
            is_spoken(&pill, "Line 14, 999") && is_spoken(&pill, "999"),
            "one that's gone can be taken off"
        );
        pill.choices.toggle_mode(TransportMode::Metro);
        assert!(is_spoken(&pill, "Metro") && !is_spoken(&pill, "All lines"));
    }

    #[test]
    fn one_that_left_is_said_to_have() {
        let pill = test_pill(|board| board.departures[0].is_off_board = true);
        let [tab, card] = views(&pill, "en");
        assert!(!spoken_texts(&tab.root)[0].contains("Fantasiparken"));
        let spoken = spoken_texts(&card.root);
        assert!(
            spoken.iter().any(|text| text.starts_with("11 towards Fantasiparken, departed, ")),
            "{spoken:#?}"
        );
    }

    #[test]
    fn two_alike_are_both_shown() {
        let pill = test_pill(|board| board.departures.push(board.departures[0].clone()));
        let [_, card] = views(&pill, "en");
        assert_eq!(spoken_texts(&card.root).iter().filter(|text| text.starts_with("11 towards")).count(), 2);
    }

    #[test]
    fn a_trip_is_said_in_whole_words() {
        let mut pill = test_pill(|_| {});
        pill.page = Page::Trip;
        let found_journeys =
            built_in_provider("sl").and_then(|sl| sl.read_journeys(&sample()["trip"])).unwrap_or_default();
        let journeys: Vec<Journey> = build_journeys(found_journeys, None, true, NOW_MS);
        pill.trip
            .set_destination(Destination { name: "Yttertest".into(), goal: Goal::Stop("1".into()) }, NOW_MS);
        assert!(pill.trip.take_due_question(NOW_MS).is_some());
        pill.trip.handle_result(1, Some(journeys), NOW_MS);
        let spoken = spoken_texts(&views(&pill, "en")[1].root);
        let spoken_trip = spoken.iter().find(|text| text.contains("1 change")).cloned().unwrap_or_default();
        assert!(
            ["28", "29"].iter().any(|minutes| {
                spoken_trip == format!("leave in 7 minutes, {minutes} minutes, 1 change, 17, walk, 900")
            }),
            "{spoken:#?}"
        );
        assert!(spoken.iter().any(|text| text == "Testby C  →  Yttertest"));
        let is_shown = |pill: &TestPill, id: &str| views(pill, "en")[1].root.find(id).is_some();
        assert!(is_shown(&pill, "later") && !is_shown(&pill, "earlier"), "nothing is earlier than now");
        pill.trip.time_mode = trip::TimeMode::Leave;
        assert!(is_shown(&pill, "earlier"));
        let is_said = |pill: &TestPill, expected: &str| {
            spoken_texts(&views(pill, "en")[1].root).iter().any(|text| text == expected)
        };
        pill.trip.handle_result(2, Some(Vec::new()), NOW_MS);
        assert!(pill.trip.ask_for_more(SearchDirection::Later, NOW_MS).is_some());
        assert!(is_said(&pill, "Searching trips…"));
        pill.trip.handle_result(3, Some(Vec::new()), NOW_MS);
        assert!(is_said(&pill, "No trips found") && is_shown(&pill, "later"));

        let in_a_day = |journey: &Journey| Journey {
            departs_at: journey.departs_at + 24 * 60 * MINUTE_MS,
            ..journey.clone()
        };
        let tomorrow = pill.trip.journeys_since(NOW_MS).map(in_a_day).next().unwrap_or_default();
        // The card is on the 17th.
        let says_day = |pill: &TestPill| {
            spoken_texts(&views(pill, "en")[1].root).iter().any(|text| text.contains(" 18, "))
        };
        assert!(!says_day(&pill));
        pill.trip.state = TripState::Journeys(vec![tomorrow]);
        assert!(says_day(&pill), "a trip on another day says which");
    }

    #[test]
    fn a_board_that_has_run_out_doesnt_say_that_nothing_more_leaves() {
        let tab_and_card =
            |pill: &TestPill| views(pill, "en").map(|view| spoken_texts(&view.root).join("; ")).join("; ");
        let empty_pill = test_pill(|board| board.departures.clear());
        assert!(tab_and_card(&empty_pill).to_lowercase().contains("no more departures"));
        // The departures have left, and no new ones have been fetched, because the user is away.
        let run_out_pill = test_pill(|board| {
            board.departures.iter_mut().for_each(|departure| departure.expected = NOW_MS - 10 * MINUTE_MS);
        });
        let texts = tab_and_card(&run_out_pill);
        assert!(!texts.to_lowercase().contains("no more departures") && texts.contains("updated"), "{texts}");
    }

    #[test]
    fn it_wakes_as_a_minute_goes() {
        let pill = test_pill(|_| {});
        let texts = load_texts(&Surroundings::default());
        let settings = Settings::new();
        let provider = DepartureProvider::from_id("sl");
        let ms_until_change = |now, is_open| {
            let view_data = ViewData {
                texts: &texts,
                date_time_format: DateTimeFormat::default(),
                settings: &settings,
                provider,
                choices: &pill.choices,
                stop: None,
                home_stop: None,
                timetable: &pill.timetable,
                page: pill.page,
                search: &pill.search,
                trip: &pill.trip,
                choosing_reminder_for: None,
                reminder_receivers: &[],
                unfolded_choice: pill.unfolded_choice,
                focus_action: None,
                can_show_map: false,
                shown_since: NOW_MS,
                now,
            };
            view_data.next_change_at(is_open).map(|time| time - now)
        };
        // The departure at 13:05:00 is next, and after it the one at 13:15:30.
        assert_eq!(ms_until_change(NOW_MS, false), Some(1));
        assert_eq!(ms_until_change(NOW_MS + 1, false), Some(MINUTE_MS / 2));
        assert_eq!(ms_until_change(NOW_MS + MINUTE_MS, true), Some(1));
    }
}
