//! What the calendar shows: the date on the bar, the month, and next to it a day, a week or an event.

use crate::{
    agenda::{Agenda, Event, Trouble},
    calendars::{Calendar, Colors},
    month,
    place::Spot,
};
use jiff::{ToSpan, civil::Date};
use ostrobar_pill::{
    Clock, Event as Sent, Settings, Sun, Units, Words, moment, now, number,
    parts::{aligned, bold, button, capital, chip, column, glyph, line, scroll, send_to, small, text},
};
use ostrobar_protocol::{
    drawing::{Anchor, Fill, Paint, Shape},
    look::{Align, CardWidth, Color, TextSize},
    message::{Location, Parcel, Receiver},
    node::{Kind, Node, Only},
    view::{Part, Style, View},
};
use serde_json::Value as Json;
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// The width and height of the marks under a day's number: a line for a holiday, and a dot for each calendar
/// with an event that day.
const MARKS: (f32, f32) = (24.0, 9.0);
const MOST_DOTS: usize = 4;
/// The width and height of the calendar page with today's number on it.
const PAGE: f32 = 22.0;
/// The most characters that are shown of the next event's title when a side bar is folded out.
const LONGEST: usize = 40;
/// The width and height of the bar in the calendar's colour before an event.
const BAR: (f32, f32) = (3.0, 28.0);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Page {
    #[default]
    Day,
    Week,
}

/// What the user has filled in so far in the form.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Editing {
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
    pub opened: (String, String),
    /// The number of the form. It is part of the ids of the fields, so that another form gets new fields.
    pub round: u64,
}

impl Editing {
    /// Creates an empty form for an event that lasts an hour from `start`.
    pub fn new(uid: Option<String>, calendar: String, start: u16) -> Self {
        let (title, location, opened, round) = (String::new(), String::new(), Default::default(), 0);
        Self { uid, calendar, title, location, all_day: false, start, end: (start + 60) % DAY, opened, round }
    }

    /// Changes the start. The end moves as much, so that the event lasts as long as before.
    pub fn start_at(&mut self, start: u16) {
        let lasts = (self.end + DAY - self.start) % DAY;
        self.start = start % DAY;
        self.end = (self.start + lasts) % DAY;
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Doing {
    Saving,
    Deleting,
}

/// Returns the key of a text that says why the event can't be changed here, or `None` if it can.
pub fn why_not(event: &Event, calendars: &[Calendar]) -> Option<&'static str> {
    let writable = calendars.iter().any(|one| one.name == event.calendar && !one.read_only);
    // An event that goes on past midnight still counts as being on one day.
    let overnight =
        event.times.is_some_and(|(start, end)| end <= start) && event.last == event.first.tomorrow().ok()?;
    if event.repeats {
        Some("a_repeating_event_change_it_in")
    } else if !writable {
        Some("this_calendar_is_read_only")
    } else if event.first != event.last && !overnight {
        Some("over_several_days_change_it_in")
    } else {
        None
    }
}

/// The number of minutes in a day.
const DAY: u16 = 24 * 60;

/// A way to get to the open event in time, from an answer to "leave-by".
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Way {
    /// The means of transport: "transit", "walk", "bike" or "car".
    pub mode: String,
    /// When to leave, in milliseconds since 1970.
    pub leave: i64,
    /// When the user arrives, in milliseconds since 1970.
    pub arrive: i64,
    /// A name from the answer, such as "bus 4". `by` is the pill that answered.
    pub label: String,
    pub by: String,
}

/// Reads the ways from an answer, which is either one or a list. Those that the user is too late for are left
/// out.
pub fn ways(answer: &Json, by: &str, now: i64) -> Vec<Way> {
    let all = answer.as_array().cloned().unwrap_or_else(|| vec![answer.clone()]);
    let way = |one: &Json| {
        let leave = one["leave"].as_i64().filter(|leave| *leave > now)?;
        let text = |key: &str| one[key].as_str().unwrap_or_default().to_owned();
        let arrive = one["arrive"].as_i64().filter(|arrive| *arrive >= leave)?;
        Some(Way { mode: text("mode"), leave, arrive, label: text("label"), by: by.into() })
    };
    all.iter().filter_map(way).collect()
}

/// Prepares an event to be sent to another pill, with a reminder `alarm` minutes before it. Returns `None`
/// for an event that lasts all day, because it has no time to give a reminder at.
///
/// `part` says what is sent if it isn't the event itself, such as "leave". If the same part is sent again,
/// the receiver moves what it already has. Each day of a repeating event is sent as an event of its own.
pub fn parcel(event: &Event, alarm: i64, part: Option<&str>) -> Option<Parcel> {
    let (start, end) = event.times?;
    let mut uid = if event.repeats { format!("{}-{}", event.uid, event.first) } else { event.uid.clone() };
    let key = part.map_or_else(|| uid.clone(), |part| format!("{uid}|{part}"));
    if let Some(part) = part {
        uid = format!("{uid}-{part}");
    }
    let start = moment(event.first, start);
    let end = moment(event.last, end).max(start);
    let sent = Sent {
        uid,
        title: event.title.clone(),
        start,
        end,
        all_day: false,
        location: event.location.clone(),
        alarm: Some(alarm.max(0)),
    };
    let data = sent.write(now());
    Some(Parcel { kind: "text/calendar".into(), data, label: event.title.clone(), key: Some(key) })
}

/// What is shown together with the open event. It comes from [`crate::Around`].
pub struct Around<'a> {
    pub ways: &'a [Way],
    /// The question about when to leave has been asked, but not all answers have come.
    pub finding: bool,
    pub asked: bool,
    pub takers: &'a HashMap<&'static str, Vec<Receiver>>,
    pub sent_to: &'a [String],
}

/// Everything that is shown for one entry.
pub struct Now<'a> {
    pub words: &'a Words,
    pub clock: Clock,
    pub units: Units,
    pub settings: &'a Settings,
    pub agenda: &'a Agenda,
    pub trouble: Option<Trouble>,
    pub colors: &'a Colors,
    pub today: Date,
    /// The time now, in minutes after midnight.
    pub minutes: u16,
    pub selected: Date,
    /// Any day in the month that is shown.
    pub month: Date,
    pub page: Page,
    /// Whether a screen reader says the name of the month when it changes.
    pub says_month: bool,
    /// The event that is open. It is shown instead of the list of events.
    pub event: Option<&'a Event>,
    /// The form. It is shown instead of the list and the event.
    pub form: Option<&'a Editing>,
    /// The card asks the user to confirm that the open event should be deleted.
    pub asks_delete: bool,
    pub doing: Option<Doing>,
    /// The key of a text that says how the last change went.
    pub said: Option<&'a str>,
    pub calendars: &'a [Calendar],
    /// The shortcuts are shown instead of everything else next to the month.
    pub lists_keys: bool,
    /// The id of the element that gets the keyboard focus. With `None`, it is the month.
    pub focus: Option<&'a str>,
    pub keys: &'a BTreeMap<String, Vec<String>>,
    /// The weather for each day, from another pill.
    pub weather: &'a [Json],
    pub location: Option<&'a Location>,
    /// The open event's place, or how the search for it is going.
    pub place: Option<&'a Spot>,
    pub around: Option<Around<'a>>,
}

impl Now<'_> {
    fn t(&self, key: &str) -> String {
        self.words.t(key, &[])
    }

    pub fn view(&self, part: Part) -> View {
        let (root, width) = match part {
            Part::Tab => (self.tab(), CardWidth::S),
            Part::Peek => (self.month(false), CardWidth::S),
            Part::Full => (self.full(), CardWidth::L),
        };
        let round = self.form.map(|form| format!("title:{}", form.round));
        let focus = match part {
            Part::Full if self.form.is_some() => round.as_deref().unwrap_or("month"),
            Part::Full if self.asks_delete => "unconfirm",
            Part::Full if self.event.is_some() || self.lists_keys => "back",
            Part::Full => self.focus.unwrap_or("month"),
            _ => "month",
        };
        let name = self.t("pill_name");
        View { root, name, width, style: Style::Card, focus: (part != Part::Tab).then(|| focus.into()) }
    }

    fn tab(&self) -> Node {
        let icon = || glyph("calendar", TextSize::Body, "text");
        let date = text(self.clock.day(self.today), TextSize::Body, "text");
        let mut whole = vec![icon(), text(self.clock.whole_day(self.today), TextSize::Body, "text")];
        whole.extend(self.next().map(|next| text(next, TextSize::Body, "textSoft")));
        let ways = vec![
            line(1.0, vec![icon(), date]).only(Only::Across),
            self.page().only(Only::Side),
            line(1.5, whole).only(Only::Folded),
        ];
        line(0.0, ways).spoken(capital(&self.clock.written(self.today, "dddd d MMMM yyyy")))
    }

    /// Draws a page of a calendar with today's number on it, for a bar at the side of the screen.
    fn page(&self) -> Node {
        let ink = || Color::theme("text");
        let edge = Paint { stroke: Some(ink()), stroke_width: Some(1.5), ..Paint::default() };
        let band = Paint { fill: Some(Fill::Color(ink())), ..Paint::default() };
        let (size, middle) = (PAGE, PAGE / 2.0);
        let shapes = vec![
            Shape::Rect { x: 1.0, y: 1.0, width: size - 2.0, height: size - 2.0, radius: 3.0, paint: edge },
            Shape::Rect { x: 1.0, y: 4.0, width: size - 2.0, height: 1.5, radius: 0.0, paint: band },
            Shape::Text {
                x: middle,
                y: size - 4.5,
                text: self.today.day().to_string(),
                size: TextSize::Tiny,
                color: Some(ink()),
                anchor: Anchor::Middle,
            },
        ];
        Node::from(Kind::Drawing { width: size, height: size, shapes, areas: Vec::new() }).spoken("")
    }

    /// Describes the next event, such as "Fri 14:00 Dentist". Holidays are skipped, and the weekday is left
    /// out if the event is today.
    fn next(&self) -> Option<String> {
        let event = self.agenda.next(self.today, self.minutes)?;
        let day = match (event.first - self.today).get_days() {
            0 => String::new(),
            1..7 => self.clock.written(event.first, "ddd"),
            _ => self.clock.day(event.first),
        };
        let time = event.times.map_or(String::new(), |(start, _)| self.clock.time_of_day(start));
        let mut title = self.title(event);
        if title.chars().count() > LONGEST {
            title = title.chars().take(LONGEST - 1).chain(['…']).collect();
        }
        Some([day, time, title].into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(" "))
    }

    // ── the month ──

    fn month(&self, full: bool) -> Node {
        let name = capital(&self.clock.written(self.month, "LLLL yyyy"));
        let step = |icon: &str, action: &str, said: &str| {
            button(String::new(), icon, action).id(action).spoken(self.t(said))
        };
        let mut name = bold(name, if full { TextSize::Title } else { TextSize::Body }, "text").grow();
        name.announce = self.says_month;
        let heading = line(
            1.0,
            vec![
                name,
                step("chevronLeft", "month:-1", "previous_month"),
                button(self.t("today_2"), "", "today").id("today"),
                step("chevronRight", "month:1", "next_month"),
            ],
        );
        column(2.0, vec![heading, self.days(full).wheel("wheel")])
    }

    fn days(&self, full: bool) -> Node {
        let start = self.clock.week_start;
        let days = month::days(self.month, start);
        let mut cells = Vec::new();
        if self.clock.week_numbers {
            cells.push(centred(vec![text(self.t("wk"), TextSize::Tiny, "textFaint")]));
        }
        for day in &days[..7] {
            let color = if is_sunday(*day) { "red" } else { "textDim" };
            let short: String = self.clock.written(*day, "ddd").chars().take(2).collect();
            cells.push(centred(vec![text(capital(&short), TextSize::Small, color)]));
        }
        cells.iter_mut().for_each(|cell| cell.spoken = Some(String::new()));
        for week in days.chunks(7) {
            let chosen = full && self.page == Page::Week && week.contains(&self.selected);
            if self.clock.week_numbers {
                cells.push(self.week_number(week[0], chosen));
            }
            cells.extend(week.iter().map(|day| self.day(*day, full, chosen)));
        }
        let columns = if self.clock.week_numbers { 8 } else { 7 };
        let grid = Kind::Grid { columns, gap: 0.5, children: cells }.into();
        let shown = if days.contains(&self.selected) { self.selected } else { self.month.first_of_month() };
        let current = if full && self.page == Page::Week && self.clock.week_numbers {
            week_id(month::week_of(shown, start))
        } else {
            day_id(shown)
        };
        let arrows = full.then(|| "arrow".into());
        Node::from(Kind::Group { current, arrows, children: vec![grid] }).id("month")
    }

    fn week_number(&self, first: Date, chosen: bool) -> Node {
        let number = month::number(first, self.clock.week_start).to_string();
        let said = self.words.t("week_2", &[("week", number.as_str().into())]);
        let color = if chosen { "highlight" } else { "textFaint" };
        press(
            week_id(first),
            said,
            chosen.then_some("bgRaised"),
            1.0,
            centred(vec![text(number, TextSize::Tiny, color)]),
        )
    }

    fn day(&self, day: Date, full: bool, week: bool) -> Node {
        let today = day == self.today;
        let here = day.first_of_month() == self.month.first_of_month();
        let chosen = full && self.page == Page::Day && day == self.selected;
        let holiday = self.agenda.on(day).any(|event| event.holiday);
        let color = match () {
            _ if today => "textOnAccent",
            _ if !here => "textFaint",
            _ if holiday || is_sunday(day) => "red",
            _ => "text",
        };
        let write = if today || chosen { bold } else { text };
        let number = write(day.day().to_string(), TextSize::Body, color);
        let behind = match () {
            _ if today => Some("highlight"),
            _ if chosen => Some("border"),
            _ if week => Some("bgRaised"),
            _ => None,
        };
        let marks = self.marks(day, if today { Some("textOnAccent") } else { None }, color, holiday, here);
        press(
            day_id(day),
            self.day_spoken(day),
            behind,
            1.0,
            aligned(0.0, Align::Center, vec![number, marks]),
        )
        .details(self.plans_spoken(day))
    }

    fn marks(&self, day: Date, dots: Option<&str>, color: &str, holiday: bool, here: bool) -> Node {
        let paint = |color: &str| Paint {
            fill: Some(Fill::Color(Color::theme(color))),
            opacity: (!here).then_some(0.4),
            ..Paint::default()
        };
        let mut shapes = Vec::new();
        if holiday {
            let (x, width) = (MARKS.0 / 2.0 - 7.0, 14.0);
            shapes.push(Shape::Rect { x, y: 0.0, width, height: 1.0, radius: 0.0, paint: paint(color) });
        }
        let calendars: BTreeSet<_> = self.agenda.on(day).map(|event| self.colors.of(&event.color)).collect();
        let count = calendars.len().min(MOST_DOTS);
        for (i, calendar) in calendars.into_iter().take(count).enumerate() {
            let x = MARKS.0 / 2.0 + (i as f32 - (count as f32 - 1.0) / 2.0) * 6.0;
            shapes.push(Shape::Circle { x, y: 5.5, radius: 2.0, paint: paint(dots.unwrap_or(calendar)) });
        }
        let (width, height) = MARKS;
        // The drawing is put in a line so that it keeps its size.
        line(0.0, vec![Node::from(Kind::Drawing { width, height, shapes, areas: Vec::new() }).spoken("")])
    }

    /// Returns a day's name for a screen reader: the whole date, and whether it is today.
    fn day_spoken(&self, day: Date) -> String {
        let date = capital(&self.clock.written(day, "dddd d MMMM yyyy"));
        if day == self.today { format!("{date}, {}", self.t("today")) } else { date }
    }

    /// Returns a day's events for a screen reader.
    fn plans_spoken(&self, day: Date) -> String {
        let plan = |event: &Event| {
            let title = self.title(event);
            if event.holiday { title } else { format!("{} {title}", self.start(event, day)) }
        };
        let plans: Vec<_> = self.agenda.on(day).map(plan).collect();
        if plans.is_empty() { self.t("nothing_planned") } else { plans.join(", ") }
    }

    // ── beside it ──

    fn full(&self) -> Node {
        let beside = match (self.trouble, self.event, self.form) {
            _ if self.lists_keys => self.key_list(),
            (Some(trouble), ..) => self.trouble(trouble),
            (None, _, Some(form)) => self.form(form),
            (None, Some(event), None) => self.open_event(event),
            (None, None, None) => self.agenda(),
        };
        // Both halves have the same width, so the days stay in the same place whatever is next to them.
        let full = Node::from(Kind::Grid { columns: 2, gap: 4.0, children: vec![self.month(true), beside] });
        // Esc goes one step back: from the form to where it was opened, from the question about deleting to
        // the event, and from an event or the shortcuts to the list.
        match () {
            () if self.form.is_some() && !self.lists_keys => full.back("cancel"),
            () if self.asks_delete => full.back("unconfirm"),
            () if self.event.is_some() || self.lists_keys => full.back("back"),
            () => full,
        }
    }

    fn agenda(&self) -> Node {
        let (name, list) = match self.page {
            Page::Day => (capital(&self.clock.written(self.selected, "dddd d MMMM")), self.one_day()),
            Page::Week => self.week(),
        };
        let mut heading = vec![
            bold(name, TextSize::Body, "text").grow(),
            chip(self.t("day"), self.page == Page::Day, "day"),
            chip(self.t("week"), self.page == Page::Week, "week"),
        ];
        if self.calendars.iter().any(|one| !one.read_only) {
            let new = Kind::Button {
                label: String::new(),
                icon: "plus".into(),
                action: "new".into(),
                accent: false,
                listens: String::new(),
            };
            heading.push(Node::from(new).id("new").spoken(self.t("key_new")));
        }
        let mut list = list;
        if let Some(said) = self.said {
            list.insert(0, small(self.t(said), "textSoft").announce());
        }
        // Another day or week gets another id, so that its list starts at the top.
        let rows = number(self.settings, "rows", 6..=40) as u16;
        let list = scroll(rows, column(1.0, list));
        column(2.0, vec![line(1.0, heading), list.id(format!("agenda:{:?}:{}", self.page, self.selected))])
    }

    fn one_day(&self) -> Vec<Node> {
        let day = self.selected;
        let mut list: Vec<_> = self.sky(day).into_iter().collect();
        list.extend(self.agenda.on(day).map(|event| self.row(event, day)));
        if self.agenda.on(day).next().is_none() {
            list.push(text(self.t("nothing_planned"), TextSize::Body, "textFaint"));
        }
        list
    }

    fn week(&self) -> (String, Vec<Node>) {
        let first = month::week_of(self.selected, self.clock.week_start);
        let last = first.saturating_add(6.days());
        let mut name =
            format!("{} – {}", self.clock.written(first, "d MMM"), self.clock.written(last, "d MMM"));
        if self.clock.week_numbers {
            let week = month::number(first, self.clock.week_start).to_string();
            name = format!("{}  ·  {name}", self.words.t("week_2", &[("week", week.into())]));
        }
        let mut list = Vec::new();
        for day in first.series(1.day()).take(7) {
            let color = if day == self.today { "highlight" } else { "textSoft" };
            let date = bold(capital(&self.clock.written(day, "dddd d MMM")), TextSize::Body, color);
            let id = format!("show:{day}");
            let heading = Kind::Press { action: id.clone(), aside: None, child: Box::new(date) };
            let heading = Node::from(heading).id(id).spoken(self.day_spoken(day)).grow();
            list.push(line(1.0, [Some(heading), self.sky(day)].into_iter().flatten().collect()));
            list.extend(self.agenda.on(day).map(|event| self.row(event, day)));
        }
        (name, list)
    }

    /// Shows the day's weather, and when the sun rises and sets.
    fn sky(&self, day: Date) -> Option<Node> {
        let date = day.to_string();
        let (mut parts, mut said) = (Vec::new(), Vec::new());
        let faint = |what: String| text(what, TextSize::Small, "textFaint");
        if let Some(weather) = self.weather.iter().find(|one| one["date"] == date.as_str())
            && let (Some(low), Some(high)) = (weather["min"].as_f64(), weather["max"].as_f64())
        {
            let (low, high) = (self.units.temperature(low), self.units.temperature(high));
            let (icon, word) = condition(weather["condition"].as_str().unwrap_or_default());
            parts.extend([glyph(icon, TextSize::Small, "textFaint"), faint(format!("{high} / {low}"))]);
            let word = self.t(word);
            said.push(
                self.words.t("to", &[("condition", word.into()), ("low", low.into()), ("high", high.into())]),
            );
        }
        if let Some(at) = self.location
            && let Sun::Rises { rise, set } = Sun::on(day, at.lat, at.lon)
        {
            let (rise, set) = (self.clock.time(rise), self.clock.time(set));
            parts.extend([glyph("sunrise", TextSize::Small, "textFaint"), faint(rise.clone())]);
            parts.extend([glyph("sunset", TextSize::Small, "textFaint"), faint(set.clone())]);
            said.push(self.words.t("sunrise_sunset", &[("sunrise", rise.into()), ("sunset", set.into())]));
        }
        (!parts.is_empty()).then(|| line(1.0, parts).spoken(said.join(", ")))
    }

    fn row(&self, event: &Event, day: Date) -> Node {
        let title = self.title(event);
        let time = self.times(event, day);
        let about = [event.location.as_str(), &event.calendar];
        let about: Vec<_> = about.into_iter().filter(|part| !part.is_empty()).collect();
        let what = vec![
            text(title.clone(), TextSize::Body, "text"),
            text(about.join("  ·  "), TextSize::Small, "textFaint"),
        ];
        let when = text(time.clone(), TextSize::Small, "textSoft");
        let parts = vec![self.bar(event), column(0.0, what).grow(), when];
        let said = [time.as_str(), &title, &event.location];
        let said: Vec<_> = said.into_iter().filter(|part| !part.is_empty()).collect();
        press(row_id(event, day), said.join(", "), None, 0.0, line(2.0, parts))
    }

    fn bar(&self, event: &Event) -> Node {
        let paint =
            Paint { fill: Some(Fill::Color(Color::theme(self.colors.of(&event.color)))), ..Paint::default() };
        let (width, height) = BAR;
        let shapes = vec![Shape::Rect { x: 0.0, y: 0.0, width, height, radius: width / 2.0, paint }];
        Node::from(Kind::Drawing { width, height, shapes, areas: Vec::new() }).spoken("")
    }

    fn title(&self, event: &Event) -> String {
        if event.title.is_empty() { self.t("no_title") } else { event.title.clone() }
    }

    fn start(&self, event: &Event, day: Date) -> String {
        match event.times {
            None => self.t("all_day"),
            Some((start, _)) if event.first == day => self.clock.time_of_day(start),
            Some(_) => "…".into(),
        }
    }

    /// Returns the event's times on one of its days. If the event continues on another day, that end is left
    /// open, such as "22:30–…".
    fn times(&self, event: &Event, day: Date) -> String {
        let Some((_, end)) = event.times else { return self.t("all_day") };
        let end = if event.last == day { self.clock.time_of_day(end) } else { "…".into() };
        format!("{}–{end}", self.start(event, day))
    }

    fn open_event(&self, event: &Event) -> Node {
        let date = |day| capital(&self.clock.written(day, "dddd d MMMM"));
        let when = match event.times {
            None if event.first == event.last => format!("{}, {}", date(event.first), self.t("all_day")),
            None => format!("{} – {}", date(event.first), date(event.last)),
            Some(_) if event.first == event.last => {
                format!("{}, {}", date(event.first), self.times(event, event.first))
            }
            Some((start, end)) => {
                let time = |minutes| self.clock.time_of_day(minutes);
                format!("{} {} – {} {}", date(event.first), time(start), date(event.last), time(end))
            }
        };
        let title = Kind::Text {
            text: self.title(event),
            size: TextSize::Title,
            color: Some(Color::theme("text")),
            bold: true,
            wrap: true,
        };
        let mut about = vec![small(when, "textSoft")];
        if !event.location.is_empty() {
            let state = match self.place {
                Some(Spot::Finding) => format!("  ·  {}", self.t("finding_the_place")),
                Some(Spot::Nowhere) => format!("  ·  {}", self.t("not_found_on_the_map")),
                _ => String::new(),
            };
            let place = vec![
                glyph("location", TextSize::Body, "textSoft"),
                small(format!("{}{state}", event.location), "text").grow(),
            ];
            about.push(line(1.0, place));
        }
        if let Some(around) = &self.around {
            about.extend(self.sharing(event, around));
        }
        let mut of = event.calendar.clone();
        if event.repeats {
            of = format!("{of}  ·  {}", self.t("repeats"));
        }
        about.push(small(of, "textFaint"));
        if !event.description.is_empty() {
            about.push(small(event.description.clone(), "textSoft"));
        }
        let title = line(2.0, vec![self.bar(event), Node::from(title).grow()]);
        let rows = number(self.settings, "rows", 6..=40) as u16;
        let about = scroll(rows, column(1.5, about)).id("about");
        column(2.0, vec![title, about, self.event_buttons(event)])
    }

    /// Shows when to leave home for the event, and what can be sent to other pills: a reminder to leave, the
    /// place, and the event itself.
    fn sharing(&self, event: &Event, around: &Around) -> Vec<Node> {
        let by = self.settings.get("travelBy").and_then(Json::as_str).unwrap_or("transit");
        let mut rows: Vec<Node> = around.ways.iter().map(|way| self.way(way)).collect();
        if rows.is_empty() && around.asked {
            let said = if around.finding { "finding_the_way_from_home" } else { "no_way_there_in_time_from" };
            rows.push(line(
                1.0,
                vec![glyph(travel(by).1, TextSize::Body, "textSoft"), small(self.t(said), "textSoft").grow()],
            ));
        }
        let takers = |kind: &str| around.takers.get(kind).map_or(&[][..], Vec::as_slice);
        let mut send = |label: &str, what: &str, kind: &str, can: bool| {
            if can && !takers(kind).is_empty() {
                rows.push(send_to(self.t(label), &format!("send:{what}"), takers(kind)));
            }
        };
        send("reminder_then", "leave", "text/calendar", event.times.is_some() && !around.ways.is_empty());
        send("place_to", "place", "geo", matches!(self.place, Some(Spot::Found(_))));
        send("event_to", "event", "text/calendar", event.times.is_some());
        if !around.sent_to.is_empty() {
            let said = self.words.t("sent_to", &[("sent_to", around.sent_to.join(", ").into())]);
            rows.push(line(
                1.0,
                vec![glyph("check", TextSize::Small, "textFaint"), small(said, "textFaint").grow()],
            ));
        }
        rows
    }

    /// Describes a way to get there, such as "Leave home at 13:20 (25 minutes by public transport), bus 4".
    fn way(&self, way: &Way) -> Node {
        let minutes = ((way.arrive - way.leave) as f64 / 60_000.0).round().max(1.0);
        let (words, icon) = travel(&way.mode);
        let values = [
            ("time", self.clock.time(way.leave).into()),
            ("minutes", self.words.t("minutes", &[("count", minutes.into())]).into()),
            ("mode", self.t(words).into()),
        ];
        let mut said = self.words.t("leave_home_at", &values);
        if !way.label.is_empty() {
            said = format!("{said}, {}", way.label);
        }
        line(1.0, vec![glyph(icon, TextSize::Body, "textSoft"), small(said, "text").grow()])
    }

    /// Shows the buttons Back, Edit and Delete. Delete first asks the user to confirm. If the event can't be
    /// changed here, it says why instead.
    fn event_buttons(&self, event: &Event) -> Node {
        let doing =
            self.doing.map(|doing| self.t(if doing == Doing::Saving { "saving" } else { "deleting" }));
        let news = doing.or_else(|| self.said.map(|said| self.t(said)));
        let news = news.map(|said| small(said, "textSoft").announce());
        let said = news.or_else(|| why_not(event, self.calendars).map(|why| small(self.t(why), "textSoft")));
        if self.asks_delete && self.doing.is_none() {
            let (asks, cancel) = (self.t("delete_this_event"), self.t("cancel_2"));
            // The keyboard focus moves to this button, so a screen reader says the question with it.
            let spoken = format!("{asks} {cancel}");
            let buttons = vec![
                bold(asks, TextSize::Body, "text").grow(),
                button(cancel, "", "unconfirm").id("unconfirm").spoken(spoken),
                Node::from(Kind::Button {
                    label: self.t("delete"),
                    icon: "trash".into(),
                    action: "confirm".into(),
                    accent: true,
                    listens: String::new(),
                })
                .id("confirm"),
            ];
            return line(1.0, buttons);
        }
        let mut buttons = vec![button(self.t("back_2"), "chevronLeft", "back").id("back")];
        if why_not(event, self.calendars).is_none() && self.doing.is_none() {
            buttons.push(button(self.t("edit"), "", "edit").id("edit"));
            buttons.push(button(self.t("delete"), "trash", "delete").id("delete"));
        }
        column(1.0, said.into_iter().chain([line(1.0, buttons)]).collect())
    }

    /// Shows the form for a new event on the chosen day, or for changing the open one. It has the title,
    /// whether the event lasts all day, its times, the calendar if the event is new, and the location.
    fn form(&self, form: &Editing) -> Node {
        let day = self.clock.written(self.selected, "ddd d MMM");
        let heading = if form.uid.is_some() { "edit_event" } else { "new_event" };
        let heading = self.words.t(heading, &[("day", day.into())]);
        let field = |label: &str, what: &str, text: &str| {
            let field = Kind::TextField {
                label: self.t(label),
                placeholder: self.t(label),
                text: text.into(),
                action: "save".into(),
                edited: Some(what.into()),
                icon: String::new(),
                picks: None,
                ready: false,
            };
            Node::from(field).id(format!("{what}:{}", form.round))
        };
        let (title, location) = &form.opened;
        let mut rows = vec![bold(heading, TextSize::Body, "text"), field("title", "title", title)];
        let mut times = vec![chip(capital(&self.t("all_day")), form.all_day, "allDay")];
        if !form.all_day {
            let time = |label: &str, minutes: u16, action: &str| {
                // Only the times are shown. A screen reader also says what they are.
                Node::from(Kind::TimeField { label: String::new(), minutes, action: action.into() })
                    .id(action)
                    .spoken(self.t(label))
            };
            times.extend([
                time("starts", form.start, "start"),
                small("–", "textSoft").spoken(""),
                time("ends", form.end, "end"),
            ]);
        }
        rows.push(line(1.0, times));
        // An event that is changed stays in its calendar.
        if form.uid.is_none() {
            let choice =
                |one: &Calendar| chip(&one.name, one.name == form.calendar, format!("calendar:{}", one.name));
            let chips = self.calendars.iter().filter(|one| !one.read_only).map(choice).collect();
            rows.push(Node::from(Kind::Line { gap: 1.0, align: Align::Center, wrap: true, children: chips }));
        }
        rows.push(field("location_optional", "location", location));
        let doing = self.doing.map(|_| self.t("saving"));
        let said = doing.or_else(|| self.said.map(|said| self.t(said)));
        let save = Kind::Button {
            label: self.t("save"),
            icon: "check".into(),
            action: "save".into(),
            accent: true,
            listens: String::new(),
        };
        // The text comes last, so that the buttons don't move when it is shown.
        let said = small(said.unwrap_or_default(), "textSoft").grow().announce();
        let cancel = button(self.t("cancel_2"), "", "cancel").id("cancel");
        rows.push(line(1.0, vec![cancel, Node::from(save).id("save"), said]));
        column(2.0, rows)
    }

    fn back(&self) -> Node {
        line(1.0, vec![button(self.t("back_2"), "chevronLeft", "back").id("back")])
    }

    fn key_list(&self) -> Node {
        let row = |keys: String, what: &str| {
            let label = self.t(what);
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
            bold(self.t("keyboard_shortcuts"), TextSize::Title, "text"),
            row("← →".into(), "a_day"),
            row("↑ ↓".into(), "a_week"),
            row(self.keys_of("weekFirst weekLast"), "the_week_s_first_last_day"),
            row(self.keys_of("monthBefore monthAfter previous next"), "a_month_in_week_view_a"),
            row(self.keys_of("today"), "today"),
            row(self.keys_of("dayView weekView"), "day_week_view"),
            row(self.keys_of("new"), "key_new"),
            row("Enter".into(), "open_the_event"),
            row(self.keys_of("edit"), "edit_the_event"),
            row(self.keys_of("delete"), "delete_the_event"),
            row("Esc".into(), "back"),
            row(self.keys_of("keys"), "these_keys"),
            self.back(),
        ];
        column(1.5, list)
    }

    /// Returns the user's own keys for some of the pill's actions.
    fn keys_of(&self, actions: &str) -> String {
        let of = |action: &str| {
            self.keys.get(&format!("calendar.{action}")).map_or(String::new(), |k| k.join(" "))
        };
        actions.split(' ').map(of).filter(|keys| !keys.is_empty()).collect::<Vec<_>>().join("  ")
    }

    fn trouble(&self, trouble: Trouble) -> Node {
        let said = match trouble {
            Trouble::Missing => self.t("khal_isn_t_installed"),
            Trouble::Failed => self.t("couldn_t_read_the_calendars_from"),
        };
        line(1.0, vec![glyph("warning", TextSize::Body, "error"), small(said, "text").grow()])
    }
}

/// Returns the key of the text for a means of transport, and its icon.
fn travel(mode: &str) -> (&'static str, &'static str) {
    match mode {
        "walk" => ("on_foot", "walk"),
        "bike" => ("by_bike", "bike"),
        "car" => ("by_car", "car"),
        _ => ("by_public_transport", "bus"),
    }
}

/// Returns a text that identifies an event. It includes the day, because a repeating event is in the list
/// many times.
pub fn key(event: &Event) -> String {
    format!("{}:{}", event.first, event.uid)
}

/// Returns the id of an event's row on one of its days.
pub fn row_id(event: &Event, day: Date) -> String {
    format!("event:{day}:{}", key(event))
}

fn day_id(day: Date) -> String {
    format!("day:{day}")
}

fn week_id(first: Date) -> String {
    format!("week:{first}")
}

fn is_sunday(day: Date) -> bool {
    day.weekday() == jiff::civil::Weekday::Sunday
}

fn centred(children: Vec<Node>) -> Node {
    aligned(0.0, Align::Center, children)
}

/// Makes an element into a button, with its action as its id. `room` is the space around it. The days in the
/// month have some, because they would be wide but too low without it.
fn press(action: String, said: String, behind: Option<&str>, room: f32, child: Node) -> Node {
    let child = if behind.is_some() || room > 0.0 {
        let color = Some(Color::theme(behind.unwrap_or("clear")));
        Kind::Frame { color, padding: room, child: Box::new(child) }.into()
    } else {
        child
    };
    Node::from(Kind::Press { action: action.clone(), aside: None, child: Box::new(child) })
        .id(action)
        .spoken(said)
}

/// Turns the weather pill's word into an icon and the key of a text.
fn condition(word: &str) -> (&'static str, &'static str) {
    match word {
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
    use ostrobar_pill::words;
    use ostrobar_protocol::{check, message::Surroundings};
    use serde_json::json;

    /// The pills that can receive something, by its format.
    type Takers = HashMap<&'static str, Vec<Receiver>>;

    struct Show {
        language: &'static str,
        page: Page,
        selected: Date,
        event: Option<&'static str>,
        lists_keys: bool,
        trouble: Option<Trouble>,
        form: Option<Editing>,
        asks_delete: bool,
        place: Option<Spot>,
        around: Option<(Vec<Way>, Takers)>,
    }

    const THURSDAY: Show = Show {
        language: "en",
        page: Page::Day,
        selected: date(2026, 12, 3),
        event: None,
        lists_keys: false,
        trouble: None,
        form: None,
        asks_delete: false,
        place: None,
        around: None,
    };

    /// Returns everything that a screen reader reads in a part, in order. The details come after a "|".
    fn said(show: &Show, part: Part) -> Vec<String> {
        fn all(node: &Node, out: &mut Vec<String>) {
            match (&node.spoken, &node.kind) {
                (Some(spoken), _) if let Some(details) = &node.details => {
                    out.push(format!("{spoken} | {details}"));
                }
                (Some(spoken), _) => out.push(spoken.clone()),
                (
                    None,
                    Kind::Text { text, .. }
                    | Kind::Button { label: text, .. }
                    | Kind::Chip { label: text, .. },
                ) => {
                    out.push(text.clone());
                }
                (None, Kind::Row { label, value, .. }) => out.push(format!("{label}: {value}")),
                _ => node.children().iter().for_each(|child| all(child, out)),
            }
        }
        let listed = include_str!("../samples/khal.txt");
        let agenda = Agenda::new(listed, date(2026, 11, 30), date(2027, 1, 10));
        let locale = if show.language == "pl" { "pl_PL" } else { "en_GB" };
        let surroundings =
            Surroundings { language: show.language.into(), locale: locale.into(), ..Surroundings::default() };
        let settings = Settings::new();
        let calendar = |name: &str, read_only| Calendar {
            folder: name.into(),
            name: name.into(),
            color: String::new(),
            read_only,
        };
        let calendars = [calendar("Holidays", true), calendar("Home", false), calendar("Work", false)];
        let now = Now {
            words: &words(&surroundings),
            clock: Clock::new(&surroundings, &settings),
            units: Units::new(&surroundings, &settings),
            settings: &settings,
            agenda: &agenda,
            trouble: show.trouble,
            colors: &Colors::default(),
            today: date(2026, 12, 17),
            minutes: 600,
            selected: show.selected,
            month: show.selected,
            page: show.page,
            says_month: false,
            event: agenda.events().iter().find(|event| Some(event.uid.as_str()) == show.event),
            lists_keys: show.lists_keys,
            form: show.form.as_ref(),
            asks_delete: show.asks_delete,
            doing: None,
            said: None,
            calendars: &calendars,
            focus: None,
            keys: &[("calendar.next".into(), vec!["n".into(), "l".into()])].into(),
            weather: &[json!({ "date": "2026-12-03", "condition": "snow", "min": -3.6, "max": 1.2 })],
            location: None,
            place: show.place.as_ref(),
            around: show.around.as_ref().map(|(ways, takers)| Around {
                ways,
                finding: false,
                asked: true,
                takers,
                sent_to: &[],
            }),
        };
        let view = now.view(part);
        assert_eq!(check::view(&view), check::Report::default());
        let mut out = Vec::new();
        all(&view.root, &mut out);
        out.retain(|said| !said.is_empty());
        out
    }

    #[test]
    fn a_day_in_the_month_says_whats_on() {
        let said = said(&THURSDAY, Part::Peek);
        let has = |day: &str| assert!(said.iter().any(|one| one == day), "{day}: {said:?}");
        has("December 2026");
        has("Week 49");
        has("Thursday 3 December 2026 | 14:00 Dentist, 18:00 (no title)");
        has("Friday 11 December 2026 | all day Trip, … Night train");
        has("Friday 25 December 2026 | Christmas Day");
        has("Thursday 17 December 2026, today | Nothing planned");
    }

    #[test]
    fn a_month_by_itself_is_named_as_its_language_does() {
        assert_eq!(said(&Show { language: "pl", ..THURSDAY }, Part::Peek)[0], "Grudzień 2026");
    }

    #[test]
    fn a_day_has_its_weather_and_its_events() {
        let said = said(&THURSDAY, Part::Full);
        let at = said.iter().position(|one| one == "Thursday 3 December").unwrap();
        assert_eq!(
            said[at..],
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
        let said = said(&Show { page: Page::Week, selected: date(2026, 12, 10), ..THURSDAY }, Part::Full);
        let at = said.iter().position(|one| one == "Week 50  ·  7 Dec – 13 Dec").unwrap();
        assert_eq!(said[at + 4..at + 6], ["Monday 7 December 2026", "09:00–09:15, Stand-up"]);
        assert!(said.iter().any(|one| one == "22:30–…, Night train"));
        assert!(said.iter().any(|one| one == "…–07:10, Night train"), "the day after too");
    }

    #[test]
    fn an_event_is_shown_in_full() {
        let of = |event, part: usize| {
            said(&Show { event: Some(event), ..THURSDAY }, Part::Full).into_iter().rev().nth(part)
        };
        // The last three are the buttons Back, Edit and Delete.
        assert_eq!(of("dentist", 3).as_deref(), Some("Bring the card.\nSecond floor"));
        assert_eq!(of("dentist", 6).as_deref(), Some("Thursday 3 December, 14:00–14:45"));
        assert_eq!(of("dentist", 0).as_deref(), Some("Delete"));
        // An event that goes on past midnight can be changed. One that lasts several days or repeats can't.
        assert_eq!(of("night", 4).as_deref(), Some("Thursday 10 December 22:30 – Friday 11 December 07:10"));
        assert_eq!(of("trip", 3).as_deref(), Some("Friday 11 December – Sunday 13 December"));
        assert_eq!(
            of("trip", 1).as_deref(),
            Some("This event lasts several days. Change it in your calendar app")
        );
        assert_eq!(of("standup", 2).as_deref(), Some("Work  ·  repeats"));
        assert_eq!(of("standup", 1).as_deref(), Some("This event repeats. Change it in your calendar app"));
    }

    #[test]
    fn when_to_leave_and_where_it_goes() {
        let answer = json!([{ "mode": "transit", "leave": 2_000, "arrive": 1_502_000, "label": "bus 4" }, { "leave": 500 }]);
        let ways = ways(&answer, "Departures", 1_000);
        assert_eq!(ways.len(), 1, "one that's gone isn't shown");
        let taker = |id: &str, label: &str| Receiver {
            id: id.into(),
            types: Vec::new(),
            questions: Vec::new(),
            label: label.into(),
            icon: String::new(),
            shows: false,
        };
        let takers =
            [("text/calendar", vec![taker("clock.alarm", "Alarm")]), ("geo", vec![taker("map.show", "Map")])];
        let place = Spot::Found(ostrobar_pill::Geo { lat: 59.3, lon: 18.1, name: "Main street 1".into() });
        let show = Show {
            event: Some("dentist"),
            place: Some(place),
            around: Some((ways, takers.into())),
            ..THURSDAY
        };
        let said = said(&show, Part::Full);
        let at = said.iter().position(|one| one.starts_with("Leave home at")).expect("the way");
        assert!(said[at].ends_with(" (25 minutes by public transport), bus 4"), "{}", said[at]);
        assert_eq!(
            said[at + 1..at + 7],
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
        let agenda = Agenda::new(include_str!("../samples/khal.txt"), date(2026, 11, 30), date(2027, 1, 10));
        let event = |uid: &str| agenda.events().iter().find(|event| event.uid == uid).unwrap();
        let leave = parcel(event("dentist"), 40, Some("leave")).unwrap();
        assert_eq!(leave.key.as_deref(), Some("dentist|leave"));
        assert!(leave.data.contains("UID:dentist-leave\r\n") && leave.data.contains("TRIGGER:-PT40M\r\n"));
        assert!(parcel(event("trip"), 15, None).is_none(), "all day: nothing to ring at");
        let standup = parcel(event("standup"), 15, None).unwrap();
        assert!(standup.key.unwrap().starts_with("standup-2026-"), "a repeating one's day is its own");
    }

    #[test]
    fn deleting_is_asked_first() {
        let said = said(&Show { event: Some("dentist"), asks_delete: true, ..THURSDAY }, Part::Full);
        assert_eq!(said[said.len() - 3..], ["Delete this event?", "Delete this event? Cancel", "Delete"]);
    }

    #[test]
    fn the_form() {
        let new = Editing::new(None, "Work".into(), 23 * 60 + 30);
        assert_eq!(new.end, 30, "an hour on, past midnight");
        let shown = said(&Show { form: Some(new.clone()), ..THURSDAY }, Part::Full);
        let at = shown.iter().position(|one| one == "New event · Thu 3 Dec").expect("its heading");
        // The two text fields aren't in the list, because the bar reads their labels. The chips are "All day"
        // and then the calendars.
        assert_eq!(shown[at + 1..], ["All day", "Starts", "Ends", "Home", "Work", "Cancel", "Save"]);
        let mut moved = new;
        moved.start_at(10 * 60);
        assert_eq!((moved.start, moved.end), (600, 660), "it lasts as long");
        let edits = Editing { uid: Some("dentist".into()), ..moved };
        let shown = said(&Show { event: Some("dentist"), form: Some(edits), ..THURSDAY }, Part::Full);
        assert!(shown.iter().any(|one| one == "Edit event · Thu 3 Dec"), "{shown:?}");
        assert!(!shown.iter().any(|one| one == "Home"), "it stays in its calendar: {shown:?}");
    }

    #[test]
    fn the_keys_are_the_users() {
        let said = said(&Show { lists_keys: true, ..THURSDAY }, Part::Full);
        assert!(said.iter().any(|one| one.ends_with(": n l")), "{said:?}");
    }

    #[test]
    fn it_says_why_there_are_no_events() {
        let last = |trouble| said(&Show { trouble: Some(trouble), ..THURSDAY }, Part::Full).pop();
        assert_eq!(last(Trouble::Missing).as_deref(), Some("khal isn't installed."));
        assert_eq!(last(Trouble::Failed).as_deref(), Some("Your calendars can't be read."));
    }
}
