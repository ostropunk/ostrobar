//! What the calendar shows: the date on the bar, the month, and next to it a day, a week or an event.

use crate::{
    agenda::{Agenda, Event, ReadError},
    calendars::{Calendar, CalendarColors},
    event_place::PlaceSearchState,
    month,
};
use jiff::{ToSpan, civil::Date};
use ostrobar_pill::{
    CalendarEvent as SharedEvent, DateTimeFormat, Settings, SunTimes, Texts, Units,
    elements::{
        TextField, bold_text, button, capitalize, chip, column, column_aligned, glyph, line, main_button,
        scrollable, send_to_line, small_wrapped_text, text,
    },
    now, number_setting, time_on_date,
};
use ostrobar_protocol::{
    drawing::{Anchor, Fill, Paint, Shape},
    look::{Align, CardWidth, Color, TextSize},
    message::{Location, Parcel, Receiver},
    node::{BarKind, Kind, Node},
    view::{Part, Style, View},
};
use serde_json::Value as Json;
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// The width and height of the marks under a day's number: a line for a holiday, and a dot for each calendar
/// with an event that day.
const DAY_MARKS_SIZE: (f32, f32) = (24.0, 9.0);
const MAX_DOTS: usize = 4;
/// The width and height of the calendar page with today's number on it.
const PAGE_ICON_SIZE: f32 = 22.0;
/// The most characters that are shown of the next event's title when a side bar is folded out.
const MAX_TITLE_CHARACTERS: usize = 40;
/// The width and height of the bar in the calendar's colour before an event.
const COLOR_BAR_SIZE: (f32, f32) = (3.0, 28.0);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Page {
    #[default]
    Day,
    Week,
}

/// What the user has filled in so far in the form.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EditForm {
    /// The UID of the event that is changed. It is `None` for a new event.
    pub uid: Option<String>,
    /// The name of the calendar that a new event is added to.
    pub calendar: String,
    pub title: String,
    pub location: String,
    pub all_day: bool,
    /// The start and the end, in minutes after midnight.
    pub start: u16,
    pub end: u16,
    /// The title and the location that the fields started with. The bar itself keeps what the user types
    /// after that.
    pub initial_texts: (String, String),
    /// The number of the form. It is part of the ids of the fields, so that another form gets new fields.
    pub form_number: u64,
}

impl EditForm {
    /// Creates an empty form for an event that lasts an hour from `start`.
    pub fn new(uid: Option<String>, calendar: String, start: u16) -> Self {
        let (title, location, initial_texts, form_number) =
            (String::new(), String::new(), Default::default(), 0);
        Self {
            uid,
            calendar,
            title,
            location,
            all_day: false,
            start,
            end: (start + 60) % DAY_MINUTES,
            initial_texts,
            form_number,
        }
    }

    /// Changes the start. The end moves as much, so that the event lasts as long as before.
    pub fn move_start(&mut self, start: u16) {
        let duration = (self.end + DAY_MINUTES - self.start) % DAY_MINUTES;
        self.start = start % DAY_MINUTES;
        self.end = (self.start + duration) % DAY_MINUTES;
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChangeKind {
    Saving,
    Deleting,
}

/// Returns the key of a text that says why the event can't be changed here, or `None` if it can.
pub fn why_not_editable(event: &Event, calendars: &[Calendar]) -> Option<&'static str> {
    let is_writable = calendars.iter().any(|calendar| calendar.name == event.calendar && !calendar.read_only);
    // An event that goes on past midnight still counts as being on one day.
    let is_overnight = event.times.is_some_and(|(start, end)| end <= start)
        && event.last_day == event.first_day.tomorrow().ok()?;
    if event.is_repeating {
        Some("a_repeating_event_change_it_in")
    } else if !is_writable {
        Some("this_calendar_is_read_only")
    } else if event.first_day != event.last_day && !is_overnight {
        Some("over_several_days_change_it_in")
    } else {
        None
    }
}

/// The number of minutes in a day.
const DAY_MINUTES: u16 = 24 * 60;

/// A way to get to the open event in time, from an answer to "leave-by".
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TravelOption {
    /// The means of transport: "transit", "walk", "bike" or "car".
    pub mode: String,
    /// When to leave, in milliseconds since 1970.
    pub leaves_at: i64,
    /// When the user arrives, in milliseconds since 1970.
    pub arrives_at: i64,
    /// A name from the answer, such as "bus 4". `receiver_name` is the pill that answered.
    pub label: String,
    pub receiver_name: String,
}

/// Reads the ways from an answer, which is either one or a list. Those that the user is too late for are left
/// out.
pub fn read_travel_options(answer: &Json, receiver_name: &str, now: i64) -> Vec<TravelOption> {
    let options = answer.as_array().cloned().unwrap_or_else(|| vec![answer.clone()]);
    let read_option = |option: &Json| {
        let leaves_at = option["leave"].as_i64().filter(|leave| *leave > now)?;
        let read_text = |key: &str| option[key].as_str().unwrap_or_default().to_owned();
        let arrives_at = option["arrive"].as_i64().filter(|arrive| *arrive >= leaves_at)?;
        Some(TravelOption {
            mode: read_text("mode"),
            leaves_at,
            arrives_at,
            label: read_text("label"),
            receiver_name: receiver_name.into(),
        })
    };
    options.iter().filter_map(read_option).collect()
}

/// Prepares an event to be sent to another pill, with a reminder `alarm_minutes` minutes before it. Returns `None`
/// for an event that lasts all day, because it has no time to give a reminder at.
///
/// `purpose` says what is sent if it isn't the event itself, such as "leave". If the same purpose is sent
/// again, the receiver moves what it already has. Each day of a repeating event is sent as an event of its
/// own.
pub fn event_parcel(event: &Event, alarm_minutes: i64, purpose: Option<&str>) -> Option<Parcel> {
    let (start, end) = event.times?;
    let mut uid =
        if event.is_repeating { format!("{}-{}", event.uid, event.first_day) } else { event.uid.clone() };
    let key = purpose.map_or_else(|| uid.clone(), |part| format!("{uid}|{part}"));
    if let Some(part) = purpose {
        uid = format!("{uid}-{part}");
    }
    let start = time_on_date(event.first_day, start);
    let end = time_on_date(event.last_day, end).max(start);
    let sent_event = SharedEvent {
        uid,
        title: event.title.clone(),
        start,
        end,
        is_all_day: false,
        location: event.location.clone(),
        alarm_minutes: Some(alarm_minutes.max(0)),
    };
    let data = sent_event.to_ical(now());
    Some(Parcel { kind: "text/calendar".into(), data, label: event.title.clone(), key: Some(key) })
}

/// What is shown together with the open event. It comes from [`crate::EventExtras`].
pub struct EventExtrasData<'a> {
    pub travel_options: &'a [TravelOption],
    /// The question about when to leave has been asked, but not all answers have come.
    pub is_searching: bool,
    pub was_asked: bool,
    pub receivers: &'a HashMap<&'static str, Vec<Receiver>>,
    pub sent_to: &'a [String],
}

/// Everything that is shown for one entry.
pub struct ViewData<'a> {
    pub texts: &'a Texts,
    pub date_time_format: DateTimeFormat,
    pub units: Units,
    pub settings: &'a Settings,
    pub agenda: &'a Agenda,
    pub read_error: Option<ReadError>,
    pub colors: &'a CalendarColors,
    pub today: Date,
    /// The time now, in minutes after midnight.
    pub minutes_now: u16,
    pub selected_day: Date,
    /// Any day in the month that is shown.
    pub month: Date,
    pub page: Page,
    /// Whether a screen reader says the name of the month when it changes.
    pub announces_month: bool,
    /// The event that is open. It is shown instead of the list of events.
    pub open_event: Option<&'a Event>,
    /// The form. It is shown instead of the list and the event.
    pub form: Option<&'a EditForm>,
    /// The card asks the user to confirm that the open event should be deleted.
    pub is_confirming_delete: bool,
    pub ongoing_change: Option<ChangeKind>,
    /// The key of a text that says how the last change went.
    pub message_key: Option<&'a str>,
    pub calendars: &'a [Calendar],
    /// The shortcuts are shown instead of everything else next to the month.
    pub shows_shortcuts: bool,
    /// The id of the element that gets the keyboard focus. With `None`, it is the month.
    pub focus_id: Option<&'a str>,
    pub shortcuts: &'a BTreeMap<String, Vec<String>>,
    /// The weather for each day, from another pill.
    pub weather: &'a [Json],
    pub location: Option<&'a Location>,
    /// The open event's place, or how the search for it is going.
    pub place_state: Option<&'a PlaceSearchState>,
    pub extras: Option<EventExtrasData<'a>>,
}

impl ViewData<'_> {
    fn t(&self, key: &str) -> String {
        self.texts.t(key, &[])
    }

    pub fn view(&self, part: Part) -> View {
        let (root, width) = match part {
            Part::Tab => (self.tab(), CardWidth::S),
            Part::Peek => (self.month_view(false), CardWidth::S),
            Part::Full => (self.full_card(), CardWidth::L),
        };
        let title_id = self.form.map(|form| format!("title:{}", form.form_number));
        let focus = match part {
            Part::Full if self.form.is_some() => title_id.as_deref().unwrap_or("month"),
            Part::Full if self.is_confirming_delete => "unconfirm",
            Part::Full if self.open_event.is_some() || self.shows_shortcuts => "back",
            Part::Full => self.focus_id.unwrap_or("month"),
            _ => "month",
        };
        let title = self.t("pill_name");
        View { root, title, width, style: Style::Card, focus: (part != Part::Tab).then(|| focus.into()) }
    }

    fn tab(&self) -> Node {
        let calendar_icon = || glyph("calendar", TextSize::Body, "text");
        let date = text(self.date_time_format.date_without_year(self.today), TextSize::Body, "text");
        let mut full_parts = vec![
            calendar_icon(),
            text(self.date_time_format.date_with_year(self.today), TextSize::Body, "text"),
        ];
        full_parts
            .extend(self.next_event_text().map(|event_text| text(event_text, TextSize::Body, "textSoft")));
        let layouts = vec![
            line(1.0, vec![calendar_icon(), date]).only(BarKind::Across),
            self.page_icon().only(BarKind::Side),
            line(1.5, full_parts).only(BarKind::Folded),
        ];
        line(0.0, layouts)
            .spoken(capitalize(&self.date_time_format.format_date(self.today, "dddd d MMMM yyyy")))
    }

    /// Draws a page of a calendar with today's number on it, for a bar at the side of the screen.
    fn page_icon(&self) -> Node {
        let ink_color = || Color::theme("text");
        let edge_paint = Paint { stroke: Some(ink_color()), stroke_width: Some(1.5), ..Paint::default() };
        let band_paint = Paint { fill: Some(Fill::Color(ink_color())), ..Paint::default() };
        let (size, middle) = (PAGE_ICON_SIZE, PAGE_ICON_SIZE / 2.0);
        let shapes = vec![
            Shape::Rect {
                x: 1.0,
                y: 1.0,
                width: size - 2.0,
                height: size - 2.0,
                radius: 3.0,
                paint: edge_paint,
            },
            Shape::Rect { x: 1.0, y: 4.0, width: size - 2.0, height: 1.5, radius: 0.0, paint: band_paint },
            Shape::Text {
                x: middle,
                y: size - 4.5,
                text: self.today.day().to_string(),
                size: TextSize::Tiny,
                color: Some(ink_color()),
                anchor: Anchor::Middle,
            },
        ];
        Node::from(Kind::Drawing { width: size, height: size, shapes, areas: Vec::new() }).spoken("")
    }

    /// Describes the next event, such as "Fri 14:00 Dentist". Holidays are skipped, and the weekday is left
    /// out if the event is today.
    fn next_event_text(&self) -> Option<String> {
        let event = self.agenda.next_event_after(self.today, self.minutes_now)?;
        let day = match (event.first_day - self.today).get_days() {
            0 => String::new(),
            1..7 => self.date_time_format.format_date(event.first_day, "ddd"),
            _ => self.date_time_format.date_without_year(event.first_day),
        };
        let time = event.times.map_or(String::new(), |(start, _)| self.date_time_format.time_of_day(start));
        let mut title = self.title_text(event);
        if title.chars().count() > MAX_TITLE_CHARACTERS {
            title = title.chars().take(MAX_TITLE_CHARACTERS - 1).chain(['…']).collect();
        }
        Some([day, time, title].into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(" "))
    }

    // ── the month ──

    fn month_view(&self, is_full: bool) -> Node {
        let name = capitalize(&self.date_time_format.format_date(self.month, "LLLL yyyy"));
        let step_button = |icon: &str, action: &str, text_key: &str| {
            button(String::new(), icon, action).id(action).spoken(self.t(text_key))
        };
        let mut name = bold_text(name, if is_full { TextSize::Title } else { TextSize::Body }, "text").grow();
        name.announce = self.announces_month;
        let heading = line(
            1.0,
            vec![
                name,
                step_button("chevronLeft", "month:-1", "previous_month"),
                button(self.t("today_button"), "", "today").id("today"),
                step_button("chevronRight", "month:1", "next_month"),
            ],
        );
        column(2.0, vec![heading, self.days_grid(is_full).wheel("wheel")])
    }

    fn days_grid(&self, is_full: bool) -> Node {
        let week_start = self.date_time_format.week_start;
        let days = month::shown_days(self.month, week_start);
        let mut cells = Vec::new();
        if self.date_time_format.shows_week_numbers {
            cells.push(centered_column(vec![text(self.t("wk"), TextSize::Tiny, "textFaint")]));
        }
        for day in &days[..7] {
            let color = if is_sunday(*day) { "red" } else { "textDim" };
            let short_name: String = self.date_time_format.format_date(*day, "ddd").chars().take(2).collect();
            cells.push(centered_column(vec![text(capitalize(&short_name), TextSize::Small, color)]));
        }
        cells.iter_mut().for_each(|cell| cell.spoken = Some(String::new()));
        for week in days.chunks(7) {
            let is_chosen_week = is_full && self.page == Page::Week && week.contains(&self.selected_day);
            if self.date_time_format.shows_week_numbers {
                cells.push(self.week_button(week[0], is_chosen_week));
            }
            cells.extend(week.iter().map(|day| self.day_button(*day, is_full, is_chosen_week)));
        }
        let columns = if self.date_time_format.shows_week_numbers { 8 } else { 7 };
        let grid = Kind::Grid { columns, gap: 0.5, children: cells }.into();
        let focusable_day =
            if days.contains(&self.selected_day) { self.selected_day } else { self.month.first_of_month() };
        let current = if is_full && self.page == Page::Week && self.date_time_format.shows_week_numbers {
            week_id(month::first_day_of_week(focusable_day, week_start))
        } else {
            day_id(focusable_day)
        };
        let arrow_action = is_full.then(|| "arrow".into());
        Node::from(Kind::Group { current, arrow_action, children: vec![grid] }).id("month")
    }

    fn week_button(&self, first_day: Date, is_chosen: bool) -> Node {
        let number_text = month::week_number(first_day, self.date_time_format.week_start).to_string();
        let spoken = self.texts.t("week_number", &[("week", number_text.as_str().into())]);
        let color = if is_chosen { "highlight" } else { "textFaint" };
        pressable_button(
            week_id(first_day),
            spoken,
            is_chosen.then_some("bgRaised"),
            1.0,
            centered_column(vec![text(number_text, TextSize::Tiny, color)]),
        )
    }

    fn day_button(&self, day: Date, is_full: bool, is_in_chosen_week: bool) -> Node {
        let is_today = day == self.today;
        let is_in_month = day.first_of_month() == self.month.first_of_month();
        let is_chosen = is_full && self.page == Page::Day && day == self.selected_day;
        let is_holiday = self.agenda.events_on(day).any(|event| event.is_holiday);
        let color = match () {
            _ if is_today => "textOnAccent",
            _ if !is_in_month => "textFaint",
            _ if is_holiday || is_sunday(day) => "red",
            _ => "text",
        };
        let make_text = if is_today || is_chosen { bold_text } else { text };
        let number = make_text(day.day().to_string(), TextSize::Body, color);
        let background = match () {
            _ if is_today => Some("highlight"),
            _ if is_chosen => Some("border"),
            _ if is_in_chosen_week => Some("bgRaised"),
            _ => None,
        };
        let marks = self.day_marks(
            day,
            if is_today { Some("textOnAccent") } else { None },
            color,
            is_holiday,
            is_in_month,
        );
        pressable_button(
            day_id(day),
            self.spoken_day(day),
            background,
            1.0,
            column_aligned(0.0, Align::Center, vec![number, marks]),
        )
        .spoken_details(self.spoken_plans(day))
    }

    fn day_marks(
        &self,
        day: Date,
        dot_color: Option<&str>,
        color: &str,
        is_holiday: bool,
        is_in_month: bool,
    ) -> Node {
        let paint = |color: &str| Paint {
            fill: Some(Fill::Color(Color::theme(color))),
            opacity: (!is_in_month).then_some(0.4),
            ..Paint::default()
        };
        let mut shapes = Vec::new();
        if is_holiday {
            let (x, width) = (DAY_MARKS_SIZE.0 / 2.0 - 7.0, 14.0);
            shapes.push(Shape::Rect { x, y: 0.0, width, height: 1.0, radius: 0.0, paint: paint(color) });
        }
        let calendars: BTreeSet<_> =
            self.agenda.events_on(day).map(|event| self.colors.accent_color(&event.color)).collect();
        let count = calendars.len().min(MAX_DOTS);
        for (i, calendar) in calendars.into_iter().take(count).enumerate() {
            let x = DAY_MARKS_SIZE.0 / 2.0 + (i as f32 - (count as f32 - 1.0) / 2.0) * 6.0;
            shapes.push(Shape::Circle {
                x,
                y: 5.5,
                radius: 2.0,
                paint: paint(dot_color.unwrap_or(calendar)),
            });
        }
        let (width, height) = DAY_MARKS_SIZE;
        // The drawing is put in a line so that it keeps its size.
        line(0.0, vec![Node::from(Kind::Drawing { width, height, shapes, areas: Vec::new() }).spoken("")])
    }

    /// Returns a day's name for a screen reader: the whole date, and whether it is today.
    fn spoken_day(&self, day: Date) -> String {
        let date = capitalize(&self.date_time_format.format_date(day, "dddd d MMMM yyyy"));
        if day == self.today { format!("{date}, {}", self.t("today")) } else { date }
    }

    /// Returns a day's events for a screen reader.
    fn spoken_plans(&self, day: Date) -> String {
        let describe_event = |event: &Event| {
            let title = self.title_text(event);
            if event.is_holiday { title } else { format!("{} {title}", self.start_text(event, day)) }
        };
        let plans: Vec<_> = self.agenda.events_on(day).map(describe_event).collect();
        if plans.is_empty() { self.t("nothing_planned") } else { plans.join(", ") }
    }

    // ── beside it ──

    fn full_card(&self) -> Node {
        let right_side = match (self.read_error, self.open_event, self.form) {
            _ if self.shows_shortcuts => self.shortcut_list(),
            (Some(error), ..) => self.read_error_view(error),
            (None, _, Some(form)) => self.form_view(form),
            (None, Some(event), None) => self.event_view(event),
            (None, None, None) => self.agenda_view(),
        };
        // Both halves have the same width, so the days stay in the same place whatever is next to them.
        let card = Node::from(Kind::Grid {
            columns: 2,
            gap: 4.0,
            children: vec![self.month_view(true), right_side],
        });
        // Esc goes one step back: from the form to where it was opened, from the question about deleting to
        // the event, and from an event or the shortcuts to the list.
        match () {
            () if self.form.is_some() && !self.shows_shortcuts => card.on_escape("cancel"),
            () if self.is_confirming_delete => card.on_escape("unconfirm"),
            () if self.open_event.is_some() || self.shows_shortcuts => card.on_escape("back"),
            () => card,
        }
    }

    fn agenda_view(&self) -> Node {
        let (name, list) = match self.page {
            Page::Day => (
                capitalize(&self.date_time_format.format_date(self.selected_day, "dddd d MMMM")),
                self.day_list(),
            ),
            Page::Week => self.week_list(),
        };
        let mut heading = vec![
            bold_text(name, TextSize::Body, "text").grow(),
            chip(self.t("day"), self.page == Page::Day, "day"),
            chip(self.t("week"), self.page == Page::Week, "week"),
        ];
        if self.calendars.iter().any(|calendar| !calendar.read_only) {
            let new_button = Kind::Button {
                label: String::new(),
                icon: "plus".into(),
                action: "new".into(),
                accent: false,
                key_prompt: String::new(),
            };
            heading.push(Node::from(new_button).id("new").spoken(self.t("key_new")));
        }
        let mut list = list;
        if let Some(key) = self.message_key {
            list.insert(0, small_wrapped_text(self.t(key), "textSoft").announce());
        }
        // Another day or week gets another id, so that its list starts at the top.
        let rows = number_setting(self.settings, "rows", 6..=40) as u16;
        let scrolled_list = scrollable(rows, column(1.0, list));
        column(
            2.0,
            vec![
                line(1.0, heading),
                scrolled_list.id(format!("agenda:{:?}:{}", self.page, self.selected_day)),
            ],
        )
    }

    fn day_list(&self) -> Vec<Node> {
        let day = self.selected_day;
        let mut list: Vec<_> = self.weather_and_sun(day).into_iter().collect();
        list.extend(self.agenda.events_on(day).map(|event| self.event_row(event, day)));
        if self.agenda.events_on(day).next().is_none() {
            list.push(text(self.t("nothing_planned"), TextSize::Body, "textFaint"));
        }
        list
    }

    fn week_list(&self) -> (String, Vec<Node>) {
        let first_day = month::first_day_of_week(self.selected_day, self.date_time_format.week_start);
        let last_day = first_day.saturating_add(6.days());
        let mut name = format!(
            "{} – {}",
            self.date_time_format.format_date(first_day, "d MMM"),
            self.date_time_format.format_date(last_day, "d MMM")
        );
        if self.date_time_format.shows_week_numbers {
            let week_text = month::week_number(first_day, self.date_time_format.week_start).to_string();
            name = format!("{}  ·  {name}", self.texts.t("week_number", &[("week", week_text.into())]));
        }
        let mut list = Vec::new();
        for day in first_day.series(1.day()).take(7) {
            let color = if day == self.today { "highlight" } else { "textSoft" };
            let date = bold_text(
                capitalize(&self.date_time_format.format_date(day, "dddd d MMM")),
                TextSize::Body,
                color,
            );
            let id = format!("show:{day}");
            let heading = Kind::Press { action: id.clone(), aside: None, child: Box::new(date) };
            let heading = Node::from(heading).id(id).spoken(self.spoken_day(day)).grow();
            list.push(line(1.0, [Some(heading), self.weather_and_sun(day)].into_iter().flatten().collect()));
            list.extend(self.agenda.events_on(day).map(|event| self.event_row(event, day)));
        }
        (name, list)
    }

    /// Shows the day's weather, and when the sun rises and sets.
    fn weather_and_sun(&self, day: Date) -> Option<Node> {
        let date = day.to_string();
        let (mut parts, mut spoken_parts) = (Vec::new(), Vec::new());
        let faint_text = |content: String| text(content, TextSize::Small, "textFaint");
        if let Some(weather) = self.weather.iter().find(|day_weather| day_weather["date"] == date.as_str())
            && let (Some(low), Some(high)) = (weather["min"].as_f64(), weather["max"].as_f64())
        {
            let (low, high) = (self.units.format_temperature(low), self.units.format_temperature(high));
            let (icon, condition_key) = weather_look(weather["condition"].as_str().unwrap_or_default());
            parts.extend([glyph(icon, TextSize::Small, "textFaint"), faint_text(format!("{high} / {low}"))]);
            let condition_text = self.t(condition_key);
            spoken_parts.push(self.texts.t(
                "weather_in_words",
                &[("condition", condition_text.into()), ("low", low.into()), ("high", high.into())],
            ));
        }
        if let Some(location) = self.location
            && let SunTimes::RisesAndSets { rise, set } = SunTimes::on_date(day, location.lat, location.lon)
        {
            let (sunrise_text, sunset_text) =
                (self.date_time_format.time(rise), self.date_time_format.time(set));
            parts.extend([glyph("sunrise", TextSize::Small, "textFaint"), faint_text(sunrise_text.clone())]);
            parts.extend([glyph("sunset", TextSize::Small, "textFaint"), faint_text(sunset_text.clone())]);
            spoken_parts.push(
                self.texts
                    .t("sunrise_sunset", &[("sunrise", sunrise_text.into()), ("sunset", sunset_text.into())]),
            );
        }
        (!parts.is_empty()).then(|| line(1.0, parts).spoken(spoken_parts.join(", ")))
    }

    fn event_row(&self, event: &Event, day: Date) -> Node {
        let title = self.title_text(event);
        let time = self.times_text(event, day);
        let details = [event.location.as_str(), &event.calendar];
        let details: Vec<_> = details.into_iter().filter(|part| !part.is_empty()).collect();
        let description = vec![
            text(title.clone(), TextSize::Body, "text"),
            text(details.join("  ·  "), TextSize::Small, "textFaint"),
        ];
        let time_text = text(time.clone(), TextSize::Small, "textSoft");
        let parts = vec![self.color_bar(event), column(0.0, description).grow(), time_text];
        let spoken_parts = [time.as_str(), &title, &event.location];
        let spoken_parts: Vec<_> = spoken_parts.into_iter().filter(|part| !part.is_empty()).collect();
        pressable_button(row_id(event, day), spoken_parts.join(", "), None, 0.0, line(2.0, parts))
    }

    fn color_bar(&self, event: &Event) -> Node {
        let paint = Paint {
            fill: Some(Fill::Color(Color::theme(self.colors.accent_color(&event.color)))),
            ..Paint::default()
        };
        let (width, height) = COLOR_BAR_SIZE;
        let shapes = vec![Shape::Rect { x: 0.0, y: 0.0, width, height, radius: width / 2.0, paint }];
        Node::from(Kind::Drawing { width, height, shapes, areas: Vec::new() }).spoken("")
    }

    fn title_text(&self, event: &Event) -> String {
        if event.title.is_empty() { self.t("no_title") } else { event.title.clone() }
    }

    fn start_text(&self, event: &Event, day: Date) -> String {
        match event.times {
            None => self.t("all_day"),
            Some((start, _)) if event.first_day == day => self.date_time_format.time_of_day(start),
            Some(_) => "…".into(),
        }
    }

    /// Returns the event's times on one of its days. If the event continues on another day, that end is left
    /// open, such as "22:30–…".
    fn times_text(&self, event: &Event, day: Date) -> String {
        let Some((_, end)) = event.times else { return self.t("all_day") };
        let end = if event.last_day == day { self.date_time_format.time_of_day(end) } else { "…".into() };
        format!("{}–{end}", self.start_text(event, day))
    }

    fn event_view(&self, event: &Event) -> Node {
        let format_day = |day| capitalize(&self.date_time_format.format_date(day, "dddd d MMMM"));
        let time_text = match event.times {
            None if event.first_day == event.last_day => {
                format!("{}, {}", format_day(event.first_day), self.t("all_day"))
            }
            None => format!("{} – {}", format_day(event.first_day), format_day(event.last_day)),
            Some(_) if event.first_day == event.last_day => {
                format!("{}, {}", format_day(event.first_day), self.times_text(event, event.first_day))
            }
            Some((start, end)) => {
                let format_time = |minutes| self.date_time_format.time_of_day(minutes);
                format!(
                    "{} {} – {} {}",
                    format_day(event.first_day),
                    format_time(start),
                    format_day(event.last_day),
                    format_time(end)
                )
            }
        };
        let title = Kind::Text {
            text: self.title_text(event),
            size: TextSize::Title,
            color: Some(Color::theme("text")),
            bold: true,
            wrap: true,
        };
        let mut details = vec![small_wrapped_text(time_text, "textSoft")];
        if !event.location.is_empty() {
            let place_note = match self.place_state {
                Some(PlaceSearchState::Searching) => format!("  ·  {}", self.t("finding_the_place")),
                Some(PlaceSearchState::NotFound) => format!("  ·  {}", self.t("not_found_on_the_map")),
                _ => String::new(),
            };
            let place_parts = vec![
                glyph("location", TextSize::Body, "textSoft"),
                small_wrapped_text(format!("{}{place_note}", event.location), "text").grow(),
            ];
            details.push(line(1.0, place_parts));
        }
        if let Some(extras) = &self.extras {
            details.extend(self.extras_rows(event, extras));
        }
        let mut calendar_text = event.calendar.clone();
        if event.is_repeating {
            calendar_text = format!("{calendar_text}  ·  {}", self.t("repeats"));
        }
        details.push(small_wrapped_text(calendar_text, "textFaint"));
        if !event.description.is_empty() {
            details.push(small_wrapped_text(event.description.clone(), "textSoft"));
        }
        let title = line(2.0, vec![self.color_bar(event), Node::from(title).grow()]);
        let rows = number_setting(self.settings, "rows", 6..=40) as u16;
        let scrolled_details = scrollable(rows, column(1.5, details)).id("about");
        column(2.0, vec![title, scrolled_details, self.event_footer(event)])
    }

    /// Shows when to leave home for the event, and what can be sent to other pills: a reminder to leave, the
    /// place, and the event itself.
    fn extras_rows(&self, event: &Event, extras: &EventExtrasData) -> Vec<Node> {
        let travel_mode = self.settings.get("travelBy").and_then(Json::as_str).unwrap_or("transit");
        let mut rows: Vec<Node> =
            extras.travel_options.iter().map(|option| self.travel_option_row(option)).collect();
        if rows.is_empty() && extras.was_asked {
            let text_key =
                if extras.is_searching { "finding_the_way_from_home" } else { "no_way_there_found" };
            rows.push(line(
                1.0,
                vec![
                    glyph(travel_look(travel_mode).1, TextSize::Body, "textSoft"),
                    small_wrapped_text(self.t(text_key), "textSoft").grow(),
                ],
            ));
        }
        let receivers_for = |kind: &str| extras.receivers.get(kind).map_or(&[][..], Vec::as_slice);
        let mut add_send_row = |label_key: &str, item: &str, kind: &str, is_possible: bool| {
            if is_possible && !receivers_for(kind).is_empty() {
                rows.push(send_to_line(self.t(label_key), &format!("send:{item}"), receivers_for(kind)));
            }
        };
        add_send_row(
            "reminder_then",
            "leave",
            "text/calendar",
            event.times.is_some() && !extras.travel_options.is_empty(),
        );
        add_send_row(
            "place_to",
            "place",
            "geo",
            matches!(self.place_state, Some(PlaceSearchState::Found(_))),
        );
        add_send_row("event_to", "event", "text/calendar", event.times.is_some());
        if !extras.sent_to.is_empty() {
            let sent_text = self.texts.t("sent_to", &[("sent_to", extras.sent_to.join(", ").into())]);
            rows.push(line(
                1.0,
                vec![
                    glyph("check", TextSize::Small, "textFaint"),
                    small_wrapped_text(sent_text, "textFaint").grow(),
                ],
            ));
        }
        rows
    }

    /// Describes a way to get there, such as "Leave home at 13:20 (25 minutes by public transport), bus 4".
    fn travel_option_row(&self, option: &TravelOption) -> Node {
        let minutes = ((option.arrives_at - option.leaves_at) as f64 / 60_000.0).round().max(1.0);
        let (mode_key, icon) = travel_look(&option.mode);
        // The location is where the bar is. It is only the user's home if they have said so.
        let start = self.location.filter(|location| !location.home);
        let start_name = start.map(|start| match start.name.as_str() {
            "" => format!("{:.2}, {:.2}", start.lat, start.lon),
            name => name.to_owned(),
        });
        let text_key = if start_name.is_some() { "leave_place_at" } else { "leave_home_at" };
        let values = [
            ("place", start_name.unwrap_or_default().into()),
            ("time", self.date_time_format.time(option.leaves_at).into()),
            ("minutes", self.texts.t("minutes", &[("count", minutes.into())]).into()),
            ("mode", self.t(mode_key).into()),
        ];
        let mut description = self.texts.t(text_key, &values);
        if !option.label.is_empty() {
            description = format!("{description}, {}", option.label);
        }
        line(
            1.0,
            vec![glyph(icon, TextSize::Body, "textSoft"), small_wrapped_text(description, "text").grow()],
        )
    }

    /// Shows the buttons Back, Edit and Delete. Delete first asks the user to confirm. If the event can't be
    /// changed here, it says why instead.
    fn event_footer(&self, event: &Event) -> Node {
        let progress = self
            .ongoing_change
            .map(|change| self.t(if change == ChangeKind::Saving { "saving" } else { "deleting" }));
        let message = progress.or_else(|| self.message_key.map(|key| self.t(key)));
        let message_node = message.map(|message| small_wrapped_text(message, "textSoft").announce());
        let status = message_node.or_else(|| {
            why_not_editable(event, self.calendars).map(|key| small_wrapped_text(self.t(key), "textSoft"))
        });
        if self.is_confirming_delete && self.ongoing_change.is_none() {
            let (question, cancel) = (self.t("delete_this_event"), self.t("cancel_button"));
            // The keyboard focus moves to this button, so a screen reader says the question with it.
            let spoken = format!("{question} {cancel}");
            let buttons = vec![
                bold_text(question, TextSize::Body, "text").grow(),
                button(cancel, "", "unconfirm").id("unconfirm").spoken(spoken),
                main_button(self.t("delete"), "trash", "confirm").id("confirm"),
            ];
            return line(1.0, buttons);
        }
        let mut buttons = vec![button(self.t("back_button"), "chevronLeft", "back").id("back")];
        if why_not_editable(event, self.calendars).is_none() && self.ongoing_change.is_none() {
            buttons.push(button(self.t("edit"), "", "edit").id("edit"));
            buttons.push(button(self.t("delete"), "trash", "delete").id("delete"));
        }
        column(1.0, status.into_iter().chain([line(1.0, buttons)]).collect())
    }

    /// Shows the form for a new event on the chosen day, or for changing the open one. It has the title,
    /// whether the event lasts all day, its times, the calendar if the event is new, and the location.
    fn form_view(&self, form: &EditForm) -> Node {
        let day = self.date_time_format.format_date(self.selected_day, "ddd d MMM");
        let heading = if form.uid.is_some() { "edit_event" } else { "new_event" };
        let heading = self.texts.t(heading, &[("day", day.into())]);
        let text_field = |label_key: &str, field_name: &str, text: &str| {
            let field = TextField {
                label: self.t(label_key),
                placeholder: self.t(label_key),
                text: text.into(),
                action: "save".into(),
                edited: Some(field_name.into()),
                ..TextField::default()
            };
            Node::from(field).id(format!("{field_name}:{}", form.form_number))
        };
        let (title, location) = &form.initial_texts;
        let mut rows = vec![bold_text(heading, TextSize::Body, "text"), text_field("title", "title", title)];
        let mut times = vec![chip(capitalize(&self.t("all_day")), form.all_day, "allDay")];
        if !form.all_day {
            let time_field = |label_key: &str, minutes: u16, action: &str| {
                // Only the times are shown. A screen reader also says what they are.
                Node::from(Kind::TimeField { label: String::new(), minutes, action: action.into() })
                    .id(action)
                    .spoken(self.t(label_key))
            };
            times.extend([
                time_field("starts", form.start, "start"),
                small_wrapped_text("–", "textSoft").spoken(""),
                time_field("ends", form.end, "end"),
            ]);
        }
        rows.push(line(1.0, times));
        // An event that is changed stays in its calendar.
        if form.uid.is_none() {
            let calendar_chip = |calendar: &Calendar| {
                chip(&calendar.name, calendar.name == form.calendar, format!("calendar:{}", calendar.name))
            };
            let chips =
                self.calendars.iter().filter(|calendar| !calendar.read_only).map(calendar_chip).collect();
            rows.push(Node::from(Kind::Line { gap: 1.0, align: Align::Center, wrap: true, children: chips }));
        }
        rows.push(text_field("location_optional", "location", location));
        let progress = self.ongoing_change.map(|_| self.t("saving"));
        let message = progress.or_else(|| self.message_key.map(|key| self.t(key)));
        let save_button = main_button(self.t("save"), "check", "save");
        // The text comes last, so that the buttons don't move when it is shown.
        let message_node = small_wrapped_text(message.unwrap_or_default(), "textSoft").grow().announce();
        let cancel_button = button(self.t("cancel_button"), "", "cancel").id("cancel");
        rows.push(line(1.0, vec![cancel_button, save_button.id("save"), message_node]));
        column(2.0, rows)
    }

    fn back_line(&self) -> Node {
        line(1.0, vec![button(self.t("back_button"), "chevronLeft", "back").id("back")])
    }

    fn shortcut_list(&self) -> Node {
        let shortcut_row = |keys: String, label_key: &str| {
            let label = self.t(label_key);
            Node::from(Kind::Row {
                label,
                value: keys,
                icon: String::new(),
                app: String::new(),
                color: None,
                action: None,
            })
        };
        let list = vec![
            bold_text(self.t("keyboard_shortcuts"), TextSize::Title, "text"),
            shortcut_row("← →".into(), "a_day"),
            shortcut_row("↑ ↓".into(), "a_week"),
            shortcut_row(self.shortcut_keys("weekFirst weekLast"), "the_week_s_first_last_day"),
            shortcut_row(
                self.shortcut_keys("monthBefore monthAfter previous next"),
                "a_month_in_week_view_a",
            ),
            shortcut_row(self.shortcut_keys("today"), "today"),
            shortcut_row(self.shortcut_keys("dayView weekView"), "day_week_view"),
            shortcut_row(self.shortcut_keys("new"), "key_new"),
            shortcut_row("Enter".into(), "open_the_event"),
            shortcut_row(self.shortcut_keys("edit"), "edit_the_event"),
            shortcut_row(self.shortcut_keys("delete"), "delete_the_event"),
            shortcut_row("Esc".into(), "back"),
            shortcut_row(self.shortcut_keys("keys"), "these_keys"),
            self.back_line(),
        ];
        column(1.5, list)
    }

    /// Returns the user's own keys for some of the pill's actions.
    fn shortcut_keys(&self, actions: &str) -> String {
        let keys_for = |action: &str| {
            self.shortcuts.get(&format!("calendar.{action}")).map_or(String::new(), |keys| keys.join(" "))
        };
        actions.split(' ').map(keys_for).filter(|keys| !keys.is_empty()).collect::<Vec<_>>().join("  ")
    }

    fn read_error_view(&self, error: ReadError) -> Node {
        let message = match error {
            ReadError::KhalMissing => self.t("khal_isn_t_installed"),
            ReadError::KhalFailed => self.t("couldn_t_read_the_calendars_from"),
        };
        line(1.0, vec![glyph("warning", TextSize::Body, "error"), small_wrapped_text(message, "text").grow()])
    }
}

/// Returns the key of the text for a means of transport, and its icon.
fn travel_look(mode: &str) -> (&'static str, &'static str) {
    match mode {
        "walk" => ("on_foot", "walk"),
        "bike" => ("by_bike", "bike"),
        "car" => ("by_car", "car"),
        _ => ("by_public_transport", "bus"),
    }
}

/// Returns a text that identifies an event. It includes the day, because a repeating event is in the list
/// many times.
pub fn event_key(event: &Event) -> String {
    format!("{}:{}", event.first_day, event.uid)
}

/// Returns the id of an event's row on one of its days.
pub fn row_id(event: &Event, day: Date) -> String {
    format!("event:{day}:{}", event_key(event))
}

fn day_id(day: Date) -> String {
    format!("day:{day}")
}

fn week_id(first_day: Date) -> String {
    format!("week:{first_day}")
}

fn is_sunday(day: Date) -> bool {
    day.weekday() == jiff::civil::Weekday::Sunday
}

fn centered_column(children: Vec<Node>) -> Node {
    column_aligned(0.0, Align::Center, children)
}

/// Makes an element into a button, with its action as its id. `padding` is the space around it. The days in the
/// month have some, because they would be wide but too low without it.
fn pressable_button(
    action: String,
    spoken: String,
    background: Option<&str>,
    padding: f32,
    child: Node,
) -> Node {
    let child = if background.is_some() || padding > 0.0 {
        let color = Some(Color::theme(background.unwrap_or("clear")));
        Kind::Frame { color, padding, child: Box::new(child) }.into()
    } else {
        child
    };
    Node::from(Kind::Press { action: action.clone(), aside: None, child: Box::new(child) })
        .id(action)
        .spoken(spoken)
}

/// Turns the weather pill's word into an icon and the key of a text.
fn weather_look(condition: &str) -> (&'static str, &'static str) {
    match condition {
        "clear" => ("weatherClear", "clear"),
        "partly" => ("weatherPartlyCloudy", "partly_cloudy"),
        "fog" => ("weatherFog", "fog"),
        "rain" => ("weatherRain", "rain"),
        "sleet" => ("weatherSleet", "sleet"),
        "snow" => ("weatherSnow", "snow"),
        "thunder" => ("weatherThunder", "thunder"),
        _ => ("weatherCloudy", "cloudy"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::civil::date;
    use ostrobar_pill::load_texts;
    use ostrobar_protocol::{check, message::Surroundings};
    use serde_json::json;

    /// The pills that can receive something, by its format.
    type Receivers = HashMap<&'static str, Vec<Receiver>>;

    #[derive(Clone)]
    struct TestView {
        language: &'static str,
        page: Page,
        selected_day: Date,
        open_event_uid: Option<&'static str>,
        shows_shortcuts: bool,
        read_error: Option<ReadError>,
        form: Option<EditForm>,
        is_confirming_delete: bool,
        place_state: Option<PlaceSearchState>,
        extras: Option<(Vec<TravelOption>, Receivers)>,
        location: Option<Location>,
    }

    const THURSDAY: TestView = TestView {
        language: "en",
        page: Page::Day,
        selected_day: date(2026, 12, 3),
        open_event_uid: None,
        shows_shortcuts: false,
        read_error: None,
        form: None,
        is_confirming_delete: false,
        place_state: None,
        extras: None,
        location: None,
    };

    /// Returns everything that a screen reader reads in a part, in order. The details come after a "|".
    fn spoken_texts(test_view: &TestView, part: Part) -> Vec<String> {
        fn collect_texts(node: &Node, texts: &mut Vec<String>) {
            match (&node.spoken, &node.kind) {
                (Some(spoken), _) if let Some(details) = &node.spoken_details => {
                    texts.push(format!("{spoken} | {details}"));
                }
                (Some(spoken), _) => texts.push(spoken.clone()),
                (
                    None,
                    Kind::Text { text, .. }
                    | Kind::Button { label: text, .. }
                    | Kind::Chip { label: text, .. },
                ) => {
                    texts.push(text.clone());
                }
                (None, Kind::Row { label, value, .. }) => texts.push(format!("{label}: {value}")),
                _ => node.children().iter().for_each(|child| collect_texts(child, texts)),
            }
        }
        let khal_output = include_str!("../samples/khal.txt");
        let agenda = Agenda::from_khal(khal_output, date(2026, 11, 30), date(2027, 1, 10));
        let locale = if test_view.language == "pl" { "pl_PL" } else { "en_GB" };
        let surroundings = Surroundings {
            language: test_view.language.into(),
            locale: locale.into(),
            ..Surroundings::default()
        };
        let settings = Settings::new();
        let make_calendar = |name: &str, read_only| Calendar {
            folder: name.into(),
            name: name.into(),
            color: String::new(),
            read_only,
        };
        let calendars =
            [make_calendar("Holidays", true), make_calendar("Home", false), make_calendar("Work", false)];
        let view_data = ViewData {
            texts: &load_texts(&surroundings),
            date_time_format: DateTimeFormat::new(&surroundings, &settings),
            units: Units::new(&surroundings, &settings),
            settings: &settings,
            agenda: &agenda,
            read_error: test_view.read_error,
            colors: &CalendarColors::default(),
            today: date(2026, 12, 17),
            minutes_now: 600,
            selected_day: test_view.selected_day,
            month: test_view.selected_day,
            page: test_view.page,
            announces_month: false,
            open_event: agenda
                .events()
                .iter()
                .find(|event| Some(event.uid.as_str()) == test_view.open_event_uid),
            shows_shortcuts: test_view.shows_shortcuts,
            form: test_view.form.as_ref(),
            is_confirming_delete: test_view.is_confirming_delete,
            ongoing_change: None,
            message_key: None,
            calendars: &calendars,
            focus_id: None,
            shortcuts: &[("calendar.next".into(), vec!["n".into(), "l".into()])].into(),
            weather: &[json!({ "date": "2026-12-03", "condition": "snow", "min": -3.6, "max": 1.2 })],
            location: test_view.location.as_ref(),
            place_state: test_view.place_state.as_ref(),
            extras: test_view.extras.as_ref().map(|(travel_options, receivers)| EventExtrasData {
                travel_options,
                is_searching: false,
                was_asked: true,
                receivers,
                sent_to: &[],
            }),
        };
        let view = view_data.view(part);
        assert_eq!(check::check_view(&view), check::Report::default());
        let mut spoken = Vec::new();
        collect_texts(&view.root, &mut spoken);
        spoken.retain(|text| !text.is_empty());
        spoken
    }

    #[test]
    fn a_day_in_the_month_says_whats_on() {
        let spoken = spoken_texts(&THURSDAY, Part::Peek);
        let assert_spoken =
            |expected: &str| assert!(spoken.iter().any(|text| text == expected), "{expected}: {spoken:?}");
        assert_spoken("December 2026");
        assert_spoken("Week 49");
        assert_spoken("Thursday 3 December 2026 | 14:00 Dentist, 18:00 (no title)");
        assert_spoken("Friday 11 December 2026 | all day Trip, … Night train");
        assert_spoken("Friday 25 December 2026 | Christmas Day");
        assert_spoken("Thursday 17 December 2026, today | Nothing planned");
    }

    #[test]
    fn a_month_by_itself_is_named_as_its_language_does() {
        assert_eq!(spoken_texts(&TestView { language: "pl", ..THURSDAY }, Part::Peek)[0], "Grudzień 2026");
    }

    #[test]
    fn a_day_has_its_weather_and_its_events() {
        let spoken = spoken_texts(&THURSDAY, Part::Full);
        let index = spoken.iter().position(|text| text == "Thursday 3 December").unwrap();
        assert_eq!(
            spoken[index..],
            [
                "Thursday 3 December",
                "Day",
                "Week",
                "New event",
                "snow, -4° to 1°",
                "14:00–14:45, Dentist, Main street 1, Town",
                "18:00–19:00, (no title)"
            ]
        );
    }

    #[test]
    fn a_week_has_all_its_days() {
        let spoken = spoken_texts(
            &TestView { page: Page::Week, selected_day: date(2026, 12, 10), ..THURSDAY },
            Part::Full,
        );
        let index = spoken.iter().position(|text| text == "Week 50  ·  7 Dec – 13 Dec").unwrap();
        assert_eq!(spoken[index + 4..index + 6], ["Monday 7 December 2026", "09:00–09:15, Stand-up"]);
        assert!(spoken.iter().any(|text| text == "22:30–…, Night train"));
        assert!(spoken.iter().any(|text| text == "…–07:10, Night train"), "the day after too");
    }

    #[test]
    fn an_event_is_shown_in_full() {
        let text_from_end = |event, position: usize| {
            spoken_texts(&TestView { open_event_uid: Some(event), ..THURSDAY }, Part::Full)
                .into_iter()
                .rev()
                .nth(position)
        };
        // The last three are the buttons Back, Edit and Delete.
        assert_eq!(text_from_end("dentist", 3).as_deref(), Some("Bring the card.\nSecond floor"));
        assert_eq!(text_from_end("dentist", 6).as_deref(), Some("Thursday 3 December, 14:00–14:45"));
        assert_eq!(text_from_end("dentist", 0).as_deref(), Some("Delete"));
        // An event that goes on past midnight can be changed. One that lasts several days or repeats can't.
        assert_eq!(
            text_from_end("night", 4).as_deref(),
            Some("Thursday 10 December 22:30 – Friday 11 December 07:10")
        );
        assert_eq!(text_from_end("trip", 3).as_deref(), Some("Friday 11 December – Sunday 13 December"));
        assert_eq!(
            text_from_end("trip", 1).as_deref(),
            Some("This event lasts several days. Change it in your calendar app")
        );
        assert_eq!(text_from_end("standup", 2).as_deref(), Some("Work  ·  repeats"));
        assert_eq!(
            text_from_end("standup", 1).as_deref(),
            Some("This event repeats. Change it in your calendar app")
        );
    }

    #[test]
    fn when_to_leave_and_where_it_goes() {
        let answer = json!([{ "mode": "transit", "leave": 2_000, "arrive": 1_502_000, "label": "bus 4" }, { "leave": 500 }]);
        let travel_options = read_travel_options(&answer, "Departures", 1_000);
        assert_eq!(travel_options.len(), 1, "one that's gone isn't shown");
        let receiver = |id: &str, label: &str| Receiver {
            id: id.into(),
            types: Vec::new(),
            questions: Vec::new(),
            label: label.into(),
            icon: String::new(),
            shows: false,
        };
        let receivers = [
            ("text/calendar", vec![receiver("clock.alarm", "Alarm")]),
            ("geo", vec![receiver("map.show", "Map")]),
        ];
        let place = PlaceSearchState::Found(ostrobar_pill::GeoUri {
            lat: 59.3,
            lon: 18.1,
            name: "Main street 1".into(),
        });
        let test_view = TestView {
            open_event_uid: Some("dentist"),
            place_state: Some(place),
            extras: Some((travel_options, receivers.into())),
            ..THURSDAY
        };
        let spoken = spoken_texts(&test_view, Part::Full);
        let index = spoken.iter().position(|text| text.starts_with("Leave home at")).expect("the way");
        assert!(spoken[index].ends_with(" (25 minutes by public transport), bus 4"), "{}", spoken[index]);
        let town = |name: &str| Some(Location { name: name.into(), lat: 59.33, lon: 18.07, home: false });
        for (name, start) in [("Stockholm", "Leave Stockholm at "), ("", "Leave 59.33, 18.07 at ")] {
            let spoken = spoken_texts(&TestView { location: town(name), ..test_view.clone() }, Part::Full);
            assert!(spoken.iter().any(|text| text.starts_with(start)), "{spoken:?}");
        }
        assert_eq!(
            spoken[index + 1..index + 7],
            [
                "Remind me then",
                "Remind me then: Alarm",
                "Send the place to",
                "Send the place to: Map",
                "Send the event to",
                "Send the event to: Alarm"
            ]
        );
    }

    #[test]
    fn an_event_as_a_parcel() {
        let agenda =
            Agenda::from_khal(include_str!("../samples/khal.txt"), date(2026, 11, 30), date(2027, 1, 10));
        let find_event = |uid: &str| agenda.events().iter().find(|event| event.uid == uid).unwrap();
        let leave_parcel = event_parcel(find_event("dentist"), 40, Some("leave")).unwrap();
        assert_eq!(leave_parcel.key.as_deref(), Some("dentist|leave"));
        assert!(
            leave_parcel.data.contains("UID:dentist-leave\r\n")
                && leave_parcel.data.contains("TRIGGER:-PT40M\r\n")
        );
        assert!(event_parcel(find_event("trip"), 15, None).is_none(), "all day: nothing to ring at");
        let standup_parcel = event_parcel(find_event("standup"), 15, None).unwrap();
        assert!(standup_parcel.key.unwrap().starts_with("standup-2026-"), "a repeating one's day is its own");
    }

    #[test]
    fn deleting_is_asked_first() {
        let spoken = spoken_texts(
            &TestView { open_event_uid: Some("dentist"), is_confirming_delete: true, ..THURSDAY },
            Part::Full,
        );
        assert_eq!(spoken[spoken.len() - 3..], ["Delete this event?", "Delete this event? Cancel", "Delete"]);
    }

    #[test]
    fn the_form() {
        let form = EditForm::new(None, "Work".into(), 23 * 60 + 30);
        assert_eq!(form.end, 30, "an hour on, past midnight");
        let spoken = spoken_texts(&TestView { form: Some(form.clone()), ..THURSDAY }, Part::Full);
        let index = spoken.iter().position(|text| text == "New event · Thu 3 Dec").expect("its heading");
        // The two text fields aren't in the list, because the bar reads their labels. The chips are "All day"
        // and then the calendars.
        assert_eq!(spoken[index + 1..], ["All day", "Starts", "Ends", "Home", "Work", "Cancel", "Save"]);
        let mut moved_form = form;
        moved_form.move_start(10 * 60);
        assert_eq!((moved_form.start, moved_form.end), (600, 660), "it lasts as long");
        let edit_form = EditForm { uid: Some("dentist".into()), ..moved_form };
        let spoken = spoken_texts(
            &TestView { open_event_uid: Some("dentist"), form: Some(edit_form), ..THURSDAY },
            Part::Full,
        );
        assert!(spoken.iter().any(|text| text == "Edit event · Thu 3 Dec"), "{spoken:?}");
        assert!(!spoken.iter().any(|text| text == "Home"), "it stays in its calendar: {spoken:?}");
    }

    #[test]
    fn the_keys_are_the_users() {
        let spoken = spoken_texts(&TestView { shows_shortcuts: true, ..THURSDAY }, Part::Full);
        assert!(spoken.iter().any(|text| text.ends_with(": n l")), "{spoken:?}");
    }

    #[test]
    fn it_says_why_there_are_no_events() {
        let last_text =
            |error| spoken_texts(&TestView { read_error: Some(error), ..THURSDAY }, Part::Full).pop();
        assert_eq!(last_text(ReadError::KhalMissing).as_deref(), Some("khal isn't installed."));
        assert_eq!(last_text(ReadError::KhalFailed).as_deref(), Some("Your calendars can't be read."));
    }
}
