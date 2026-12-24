//! What the pill shows: the tab, and the panel with the timer and the alarms.

use crate::{
    alarms::{Alarm, Alarms},
    timer::{State, Timer},
};
use ostrobar_pill::{
    Clock, Texts, days_ahead,
    parts::{bold_text, button, column, column_aligned, icon_chip, line, main_button, scroll, text},
    texts::padded_minutes_and_seconds,
};
use ostrobar_protocol::{
    look::{Align, CardWidth, Color, TextSize},
    node::{Kind, Node},
    view::{Style, View},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Timer,
    Alarms,
}

/// The settings for the next alarm that the user adds.
#[derive(Debug, Clone, Copy)]
pub struct New {
    pub minutes: u16,
    pub daily: bool,
}

/// Everything that decides what is shown.
pub struct Now<'a> {
    pub words: &'a Texts,
    pub page: Page,
    /// How long an alarm is snoozed, in minutes.
    pub snooze: i64,
    pub timer: &'a Timer,
    pub alarms: &'a Alarms,
    /// The alarms that are ringing now.
    pub ringing: &'a [Alarm],
    pub new: New,
    pub now: i64,
    /// When the ringing ends if nobody answers. It is `None` when nothing rings.
    pub rings: Option<i64>,
    /// The icon is faint at the moment, because it blinks while something rings.
    pub dimmed: bool,
}

/// Returns the colour and the icon for the timer's state. There is an icon too, so that nobody has to tell
/// the states apart by colour alone.
fn looks(state: State) -> (&'static str, &'static str) {
    match state {
        State::Ready => ("text", "timer"),
        State::Running { .. } => ("success", "timer"),
        State::Paused { .. } => ("warning", "pause"),
        State::Rang => ("error", "alarm"),
    }
}

impl Now<'_> {
    fn t(&self, key: &str) -> String {
        self.words.t(key, &[])
    }

    pub fn tab(&self, clock: &Clock) -> View {
        let mut parts = vec![pair("clock", clock.time(self.now), None)];
        if self.timer.state != State::Ready {
            let (color, icon) = looks(self.timer.state);
            let left = padded_minutes_and_seconds(self.timer.left(self.now));
            let mut spoken = timer_spoken(self.words, clock, self.timer, self.now);
            if !matches!(self.timer.state, State::Running { .. }) {
                spoken = format!("{spoken}, {}", self.how(clock));
            }
            let color = if self.dimmed { "textFaint" } else { color };
            parts.push(pair(icon, left, Some(color)).spoken(spoken));
        }
        let dim = |color| if self.dimmed { "textFaint" } else { color };
        if let Some(alarm) = self.ringing.last() {
            let time = clock.time_of_day(alarm.minutes);
            let spoken = format!("{}, {}", self.alarm(&time), self.t("ringing"));
            parts.push(pair("alarm", time, Some(dim("error"))).spoken(spoken));
        } else if let Some((alarm, due)) = self.alarms.next().and_then(|a| Some((a, a.due()?))) {
            let time = clock.time(due);
            let snoozed = alarm.snoozed.is_some();
            let (icon, color) = if snoozed { ("snooze", "warning") } else { ("alarm", "textDim") };
            let spoken = if snoozed {
                self.words.t("snoozed_until", &[("time", time.as_str().into())])
            } else {
                self.alarm(&time)
            };
            parts.push(pair(icon, time, Some(color)).spoken(spoken).extra());
        }
        self.view(line(2.0, parts), None)
    }

    /// Returns a text such as "Alarm 07:00".
    fn alarm(&self, time: &str) -> String {
        self.words.t("alarm_2", &[("time", time.into())])
    }

    /// Describes the timer's state in words.
    fn how(&self, clock: &Clock) -> String {
        match self.timer.state {
            State::Ready => self.t("scroll_on_the_minutes_or_seconds"),
            State::Running { ends } => self.words.t("ends_at", &[("time", clock.time(ends).into())]),
            State::Paused { .. } => self.t("paused"),
            State::Rang => self.t("time_s_up"),
        }
    }

    pub fn panel(&self, clock: &Clock) -> View {
        let chip = |page, key: &str, icon: &str| {
            let action = format!("page:{key}");
            let chip = Kind::Chip {
                plain: false,
                label: self.t(key),
                icon: icon.into(),
                on: self.page == page,
                action: action.clone(),
            };
            Node::from(chip).id(action)
        };
        let pages =
            line(1.0, vec![chip(Page::Timer, "timer", "timer"), chip(Page::Alarms, "alarm", "alarm")]);
        let mut rows = vec![pages];
        let mut under = Vec::new();
        match self.page {
            Page::Timer => rows.extend(self.timer_page(clock)),
            Page::Alarms => {
                rows.extend(self.new_alarm(clock));
                under = self.list(clock);
            }
        }
        let mut all = vec![column_aligned(3.0, Align::Center, rows)];
        all.extend(under);
        self.view(column(2.0, all), Some("main"))
    }

    /// Shows a text, and while something rings, how many seconds are left until the panel closes by itself.
    /// A screen reader doesn't say the seconds, because it would start again every second.
    fn closes(&self, text: String) -> Node {
        let Some(until) = self.rings else { return faint(text) };
        let seconds = (until - self.now + 999).div_euclid(1000).max(0);
        let closes = self.words.t("closes_in_s", &[("seconds_left", (seconds as f64).into())]);
        faint(format!("{text}  ·  {closes}")).spoken(text)
    }

    fn timer_page(&self, clock: &Clock) -> Vec<Node> {
        let left = self.timer.left(self.now);
        let (color, _) = looks(self.timer.state);
        // A screen reader reads the time as a whole, so only the first part has a spoken text.
        let time = vec![
            digits(format!("{:02}", left / 60), color)
                .id("minutes")
                .wheel("wheel:60")
                .spoken(timer_spoken(self.words, clock, self.timer, self.now)),
            digits(":".into(), color).spoken(""),
            digits(format!("{:02}", left % 60), color).id("seconds").wheel("wheel:1").spoken(""),
        ];
        let how = self.how(clock);
        let how = if self.timer.state == State::Rang { self.closes(how) } else { faint(how) };
        let mut change = vec![button(self.t("clear"), "", "clear")];
        change.extend([-5, -1, 1, 5].map(|minutes| self.more(minutes, &format!("add:{}", minutes * 60))));
        let ready = self.timer.state == State::Ready;
        let preset = |minutes: &i64| {
            let on = ready && self.timer.set == minutes * 60;
            let spoken = self.words.t("minutes", &[("count", (*minutes as f64).into())]);
            let action = format!("set:{}", minutes * 60);
            Node::from(Kind::Chip {
                plain: false,
                label: minutes.to_string(),
                icon: String::new(),
                on,
                action,
            })
            .spoken(spoken)
        };
        let presets = [1, 3, 5, 10, 15, 25, 45, 60].iter().map(preset).collect();

        // The most important button always has the id "main", so the keyboard focus stays on it when it
        // changes.
        let last = if self.timer.state == State::Rang {
            vec![
                button(self.t("restart"), "restart", "again"),
                main_button(self.t("stop"), "check", "stop").id("main"),
            ]
        } else if self.timer.ends().is_some() {
            vec![
                button(self.t("reset"), "restart", "reset"),
                main_button(self.t("pause"), "pause", "pause").id("main"),
            ]
        } else {
            // The card opens on this button, so a screen reader also says what it starts.
            let what = timer_spoken(self.words, clock, self.timer, self.now);
            let start = main_button(self.t("start"), "play", "start").id("main").details(what);
            vec![button(self.t("reset"), "restart", "reset"), start]
        };
        vec![line(0.0, time), how, line(1.0, change), line(1.0, presets), line(2.0, last)]
    }

    /// Creates a button such as "+5m". A screen reader says it in whole words.
    fn more(&self, minutes: i64, action: &str) -> Node {
        let (sign, word) = if minutes > 0 { ("+", "shift.more") } else { ("−", "shift.less") };
        let count = minutes.abs();
        let label = if count == 60 {
            self.words.t("hours_short", &[("n", 1.0.into())])
        } else {
            self.words.t("minutes_short", &[("n", (count as f64).into())])
        };
        let spoken =
            format!("{} {}", self.words.t("minutes", &[("count", (count as f64).into())]), self.t(word));
        button(format!("{sign}{label}"), "", action).spoken(spoken)
    }

    fn new_alarm(&self, clock: &Clock) -> Vec<Node> {
        let rings = self.ringing.last();
        let minutes = rings.map_or(self.new.minutes, |a| a.minutes);
        let color = if rings.is_some() { "error" } else { "text" };
        let said = clock.time_of_day(minutes);
        let (hours, rest) = said.split_once(':').unwrap_or((&said, ""));
        let (rest, half) = rest.split_once(' ').unwrap_or((rest, ""));
        let mut time = vec![
            digits(hours.into(), color).id("hours").wheel("newWheel:60").spoken(said.as_str()),
            digits(":".into(), color).spoken(""),
            digits(rest.into(), color).id("minutes").wheel("newWheel:1").spoken(""),
        ];
        if !half.is_empty() {
            let color = Some(Color::theme(color));
            let half = Kind::Text {
                text: format!(" {half}"),
                size: TextSize::Title,
                color,
                bold: true,
                wrap: false,
            };
            time.push(Node::from(half).spoken(""));
        }
        let how = match rings {
            Some(alarm) if alarm.label.is_empty() => self.closes(self.t("wake_up")),
            Some(alarm) => self.closes(alarm.label.clone()),
            None => faint(self.t("scroll_the_hours_or_minutes_then")),
        };
        let change = [-60, -5, 5, 60].map(|minutes| self.more(minutes, &format!("new:{minutes}")));
        let preset = |minutes: u16| {
            let on = rings.is_none() && self.new.minutes == minutes;
            let (spoken, action) = (clock.time_of_day(minutes), format!("newTime:{minutes}"));
            // The AM is left out, because all of these times are in the morning and five buttons with AM are
            // too wide.
            let label = spoken.split(' ').next().unwrap_or_default().to_owned();
            Node::from(Kind::Chip { plain: false, label, icon: String::new(), on, action }).spoken(spoken)
        };
        let presets = [360, 390, 420, 450, 480].map(preset);
        let last = if rings.is_some() {
            vec![
                button(
                    self.words.t("snooze_min", &[("n", self.snooze.to_string().into())]),
                    "snooze",
                    "again",
                ),
                main_button(self.t("stop"), "check", "stop").id("main"),
            ]
        } else {
            let field = Kind::TimeField { label: String::new(), minutes, action: "newTime".into() };
            let daily = Kind::Chip {
                plain: false,
                label: self.t("every_day"),
                icon: "repeat".into(),
                on: self.new.daily,
                action: "newDaily".into(),
            };
            vec![
                Node::from(field).id("time").spoken(self.t("alarm")),
                Node::from(daily).id("daily"),
                main_button(String::new(), "plus", "addAlarm").id("main").spoken(self.t("add_the_alarm")),
            ]
        };
        vec![line(0.0, time), how, line(1.0, change.into()), line(1.0, presets.into()), line(2.0, last)]
    }

    fn list(&self, clock: &Clock) -> Vec<Node> {
        let alarms = &self.alarms.0;
        if alarms.is_empty() {
            return vec![Kind::Separator.into(), faint(self.t("no_alarms_yet"))];
        }
        let one = |alarm: &Alarm| {
            let Alarm { id, daily, .. } = alarm;
            let time = clock.time_of_day(alarm.minutes);
            let rings = self.ringing.iter().any(|a| a.id == *id);
            let how = if rings { self.t("ringing") } else { self.describe(alarm, clock) };
            let when = if rings { how.clone() } else { self.when_spoken(alarm, clock) };
            let (name, how) = if alarm.label.is_empty() {
                (time.clone(), how)
            } else {
                (format!("{time}, {}", alarm.label), format!("{}  ·  {how}", alarm.label))
            };
            let on = alarm.due().is_some();
            let icon = if on || rings { "alarm" } else { "alarmOff" };
            let toggle =
                Kind::Toggle { label: time.clone(), icon: icon.into(), on, action: format!("turn:{id}") };
            let every_day = format!("{time}, {}", self.t("every_day"));
            let parts = vec![
                Node::from(toggle).id(format!("turn:{id}")).grow().spoken(name).details(when),
                icon_chip("repeat", every_day, *daily, format!("daily:{id}")),
                button(String::new(), "close", &format!("delete:{id}"))
                    .id(format!("delete:{id}"))
                    .spoken(format!("{time}, {}", self.t("delete"))),
            ];
            let color = if rings { "error" } else { "textFaint" };
            // A screen reader has already read this with the switch.
            let how = text(how, TextSize::Small, color).spoken("");
            column(0.0, vec![line(2.0, parts), how]).id(format!("alarm:{id}"))
        };
        let count = self.words.t("alarms", &[("count", alarms.len().into())]);
        let list = column(2.0, alarms.iter().map(one).collect());
        let list = if alarms.len() > 4 { scroll(12, list).id("list") } else { list };
        vec![Kind::Separator.into(), faint(count), list]
    }

    /// Describes when an alarm rings, such as "tomorrow · in 8 h 5 min", "snoozed until 07:35" or "off".
    fn describe(&self, alarm: &Alarm, clock: &Clock) -> String {
        if let Some(until) = alarm.snoozed {
            return self.words.t("snoozed_until", &[("time", clock.time(until).into())]);
        }
        if !alarm.on {
            return self.t(if alarm.daily { "every_day_off" } else { "off" });
        }
        let day = self.day(alarm, clock);
        // Counts from the start of this minute, because that is what the clock shows.
        let minutes = (alarm.at - self.now + 59_999).div_euclid(60_000).max(0) as usize;
        let until = if minutes < 60 {
            self.words.t("duration_min", &[("minutes", minutes.into())])
        } else {
            let parts = [("hours", (minutes / 60).into()), ("minutes", (minutes % 60).into())];
            self.words.t("duration_h_min", &parts)
        };
        format!("{day} · {}", self.words.t("in", &[("until_text", until.into())]))
    }

    /// Returns the day of an alarm, such as "tomorrow" or "every day".
    fn day(&self, alarm: &Alarm, clock: &Clock) -> String {
        match days_ahead(alarm.at, self.now) {
            _ if alarm.daily => self.t("every_day"),
            0 => self.t("today"),
            1 => self.t("tomorrow"),
            _ => clock.short_date(alarm.at),
        }
    }

    /// Describes when an alarm rings for a screen reader. It already says whether the alarm is on, and the
    /// time that is left would be read again every minute. It is empty for one that is off and rings once.
    fn when_spoken(&self, alarm: &Alarm, clock: &Clock) -> String {
        match alarm.snoozed {
            Some(_) => self.describe(alarm, clock),
            None if alarm.on || alarm.daily => self.day(alarm, clock),
            None => String::new(),
        }
    }

    fn view(&self, root: Node, focus: Option<&str>) -> View {
        View {
            root,
            name: self.t("pill_name"),
            width: CardWidth::S,
            style: Style::Panel,
            focus: focus.map(Into::into),
        }
    }
}

/// Returns what a screen reader says about the timer: when it ends while it runs, and otherwise its time. The
/// time that is left would be read again every second.
pub fn timer_spoken(words: &Texts, clock: &Clock, timer: &Timer, now: i64) -> String {
    let name = words.t("timer", &[]);
    match timer.state {
        State::Running { ends } => {
            format!("{name}, {}", words.t("ends_at", &[("time", clock.time(ends).into())]))
        }
        _ => format!("{name} {}", padded_minutes_and_seconds(timer.left(now))),
    }
}

fn digits(digits: String, color: &str) -> Node {
    bold_text(digits, TextSize::Display, color)
}

fn faint(said: String) -> Node {
    text(said, TextSize::Small, "textFaint")
}

fn pair(icon: &str, text: String, color: Option<&str>) -> Node {
    let color = color.map(Color::theme);
    let glyph =
        Kind::Glyph { icon: icon.into(), size: TextSize::Body, color: color.clone(), breathes: false }.into();
    let text = Kind::Text { text, size: TextSize::Body, color, bold: false, wrap: false }.into();
    line(1.0, vec![glyph, text])
}

#[cfg(test)]
mod tests {
    use super::*;
    use ostrobar_pill::{Settings, load_texts};
    use ostrobar_protocol::message::Surroundings;

    #[test]
    fn a_running_timer_isnt_read_every_second() {
        let surroundings = Surroundings { language: "en".into(), ..Surroundings::default() };
        let (words, clock) = (load_texts(&surroundings), Clock::new(&surroundings, &Settings::new()));
        let said = |state, now| timer_spoken(&words, &clock, &Timer { set: 300, state }, now);
        let running = State::Running { ends: 300_000 };
        assert_eq!(said(running, 1_000), said(running, 2_000));
        assert!(said(running, 1_000).starts_with("Timer, ends at "));
        assert_eq!(said(State::Ready, 0), "Timer 05:00");
    }
}
