//! What the pill shows: the tab, and the panel with the timer and the alarms.

use crate::{
    alarms::{Alarm, Alarms},
    timer::{Timer, TimerState},
};
use ostrobar_pill::{
    DateTimeFormat, Texts, days_ahead,
    elements::{bold_text, button, column, column_aligned, icon_chip, line, main_button, scrollable, text},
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
pub struct NewAlarm {
    pub minutes: u16,
    pub is_daily: bool,
}

/// Everything that decides what is shown.
pub struct ViewData<'a> {
    pub texts: &'a Texts,
    pub page: Page,
    /// How long an alarm is snoozed, in minutes.
    pub snooze_minutes: i64,
    pub timer: &'a Timer,
    pub alarms: &'a Alarms,
    /// The alarms that are ringing now.
    pub ringing_alarms: &'a [Alarm],
    pub new_alarm: NewAlarm,
    pub now: i64,
    /// When the ringing ends if nobody answers. It is `None` when nothing rings.
    pub ringing_ends_at: Option<i64>,
    /// The icon is faint at the moment, because it blinks while something rings.
    pub is_dimmed: bool,
}

/// Returns the colour and the icon for the timer's state. There is an icon too, so that nobody has to tell
/// the states apart by colour alone.
fn timer_look(state: TimerState) -> (&'static str, &'static str) {
    match state {
        TimerState::Ready => ("text", "timer"),
        TimerState::Running { .. } => ("success", "timer"),
        TimerState::Paused { .. } => ("warning", "pause"),
        TimerState::Rang => ("error", "alarm"),
    }
}

impl ViewData<'_> {
    fn t(&self, key: &str) -> String {
        self.texts.t(key, &[])
    }

    pub fn tab(&self, date_time_format: &DateTimeFormat) -> View {
        let mut parts = vec![icon_and_text("clock", date_time_format.time(self.now), None)];
        if self.timer.state != TimerState::Ready {
            let (color, icon) = timer_look(self.timer.state);
            let time_left = padded_minutes_and_seconds(self.timer.seconds_left(self.now));
            let mut spoken = spoken_timer(self.texts, date_time_format, self.timer, self.now);
            if !matches!(self.timer.state, TimerState::Running { .. }) {
                spoken = format!("{spoken}, {}", self.state_text(date_time_format));
            }
            let color = if self.is_dimmed { "textFaint" } else { color };
            parts.push(icon_and_text(icon, time_left, Some(color)).spoken(spoken));
        }
        let blinking_color = |color| if self.is_dimmed { "textFaint" } else { color };
        if let Some(alarm) = self.ringing_alarms.last() {
            let time = date_time_format.time_of_day(alarm.minutes);
            let spoken = format!("{}, {}", self.alarm_text(&time), self.t("ringing"));
            parts.push(icon_and_text("alarm", time, Some(blinking_color("error"))).spoken(spoken));
        } else if let Some((alarm, due_at)) =
            self.alarms.next_alarm().and_then(|next_alarm| Some((next_alarm, next_alarm.due_at()?)))
        {
            let time = date_time_format.time(due_at);
            let is_snoozed = alarm.snoozed.is_some();
            let (icon, color) = if is_snoozed { ("snooze", "warning") } else { ("alarm", "textDim") };
            let spoken = if is_snoozed {
                self.texts.t("snoozed_until", &[("time", time.as_str().into())])
            } else {
                self.alarm_text(&time)
            };
            parts.push(icon_and_text(icon, time, Some(color)).spoken(spoken).extra());
        }
        self.view(line(2.0, parts), None)
    }

    /// Returns a text such as "Alarm 07:00".
    fn alarm_text(&self, time: &str) -> String {
        self.texts.t("alarm_at", &[("time", time.into())])
    }

    /// Describes the timer's state in words.
    fn state_text(&self, date_time_format: &DateTimeFormat) -> String {
        match self.timer.state {
            TimerState::Ready => self.t("scroll_on_the_minutes_or_seconds"),
            TimerState::Running { ends_at_ms: ends } => {
                self.texts.t("ends_at", &[("time", date_time_format.time(ends).into())])
            }
            TimerState::Paused { .. } => self.t("paused"),
            TimerState::Rang => self.t("time_s_up"),
        }
    }

    pub fn full_card(&self, date_time_format: &DateTimeFormat) -> View {
        let page_chip = |page, key: &str, icon: &str| {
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
        let page_chips = line(
            1.0,
            vec![page_chip(Page::Timer, "timer", "timer"), page_chip(Page::Alarms, "alarm", "alarm")],
        );
        let mut rows = vec![page_chips];
        let mut rows_below = Vec::new();
        match self.page {
            Page::Timer => rows.extend(self.timer_page(date_time_format)),
            Page::Alarms => {
                rows.extend(self.new_alarm_page(date_time_format));
                rows_below = self.alarm_list(date_time_format);
            }
        }
        let mut sections = vec![column_aligned(3.0, Align::Center, rows)];
        sections.extend(rows_below);
        self.view(column(2.0, sections), Some("main"))
    }

    /// Shows a text, and while something rings, how many seconds are left until the panel closes by itself.
    /// A screen reader doesn't say the seconds, because it would start again every second.
    fn text_with_closing_time(&self, text: String) -> Node {
        let Some(ends_at) = self.ringing_ends_at else { return faint_text(text) };
        let seconds_left = (ends_at - self.now + 999).div_euclid(1000).max(0);
        let closes_in = self.texts.t("closes_in_s", &[("seconds_left", (seconds_left as f64).into())]);
        faint_text(format!("{text}  ·  {closes_in}")).spoken(text)
    }

    fn timer_page(&self, date_time_format: &DateTimeFormat) -> Vec<Node> {
        let seconds_left = self.timer.seconds_left(self.now);
        let (color, _) = timer_look(self.timer.state);
        // A screen reader reads the time as a whole, so only the first part has a spoken text.
        let time_parts = vec![
            time_digits(format!("{:02}", seconds_left / 60), color)
                .id("minutes")
                .wheel("wheel:60")
                .spoken(spoken_timer(self.texts, date_time_format, self.timer, self.now)),
            time_digits(":".into(), color).spoken(""),
            time_digits(format!("{:02}", seconds_left % 60), color).id("seconds").wheel("wheel:1").spoken(""),
        ];
        let state_text = self.state_text(date_time_format);
        let state_line = if self.timer.state == TimerState::Rang {
            self.text_with_closing_time(state_text)
        } else {
            faint_text(state_text)
        };
        let mut change_buttons = vec![button(self.t("clear"), "", "clear")];
        change_buttons.extend(
            [-5, -1, 1, 5].map(|minutes| self.time_step_button(minutes, &format!("add:{}", minutes * 60))),
        );
        let is_ready = self.timer.state == TimerState::Ready;
        let preset_chip = |minutes: &i64| {
            let is_set = is_ready && self.timer.set_seconds == minutes * 60;
            let spoken = self.texts.t("minutes", &[("count", (*minutes as f64).into())]);
            let action = format!("set:{}", minutes * 60);
            Node::from(Kind::Chip {
                plain: false,
                label: minutes.to_string(),
                icon: String::new(),
                on: is_set,
                action,
            })
            .spoken(spoken)
        };
        let preset_chips = [1, 3, 5, 10, 15, 25, 45, 60].iter().map(preset_chip).collect();

        // The most important button always has the id "main", so the keyboard focus stays on it when it
        // changes.
        let buttons = if self.timer.state == TimerState::Rang {
            vec![
                button(self.t("restart"), "restart", "again"),
                main_button(self.t("stop"), "check", "stop").id("main"),
            ]
        } else if self.timer.ends_at().is_some() {
            vec![
                button(self.t("reset"), "restart", "reset"),
                main_button(self.t("pause"), "pause", "pause").id("main"),
            ]
        } else {
            // The card opens on this button, so a screen reader also says what it starts.
            let spoken_timer = spoken_timer(self.texts, date_time_format, self.timer, self.now);
            let start_button =
                main_button(self.t("start"), "play", "start").id("main").spoken_details(spoken_timer);
            vec![button(self.t("reset"), "restart", "reset"), start_button]
        };
        vec![
            line(0.0, time_parts),
            state_line,
            line(1.0, change_buttons),
            line(1.0, preset_chips),
            line(2.0, buttons),
        ]
    }

    /// Creates a button such as "+5m". A screen reader says it in whole words.
    fn time_step_button(&self, minutes: i64, action: &str) -> Node {
        let (sign, word_key) = if minutes > 0 { ("+", "shift.more") } else { ("−", "shift.less") };
        let count = minutes.abs();
        let label = if count == 60 {
            self.texts.t("hours_short", &[("n", 1.0.into())])
        } else {
            self.texts.t("minutes_short", &[("n", (count as f64).into())])
        };
        let spoken =
            format!("{} {}", self.texts.t("minutes", &[("count", (count as f64).into())]), self.t(word_key));
        button(format!("{sign}{label}"), "", action).spoken(spoken)
    }

    fn new_alarm_page(&self, date_time_format: &DateTimeFormat) -> Vec<Node> {
        let ringing_alarm = self.ringing_alarms.last();
        let minutes = ringing_alarm.map_or(self.new_alarm.minutes, |alarm| alarm.minutes);
        let color = if ringing_alarm.is_some() { "error" } else { "text" };
        let time_text = date_time_format.time_of_day(minutes);
        let (hours, after_hours) = time_text.split_once(':').unwrap_or((&time_text, ""));
        let (minutes_text, am_pm) = after_hours.split_once(' ').unwrap_or((after_hours, ""));
        let mut time_parts = vec![
            time_digits(hours.into(), color).id("hours").wheel("newWheel:60").spoken(time_text.as_str()),
            time_digits(":".into(), color).spoken(""),
            time_digits(minutes_text.into(), color).id("minutes").wheel("newWheel:1").spoken(""),
        ];
        if !am_pm.is_empty() {
            let color = Some(Color::theme(color));
            let am_pm_text = Kind::Text {
                text: format!(" {am_pm}"),
                size: TextSize::Title,
                color,
                bold: true,
                wrap: false,
            };
            time_parts.push(Node::from(am_pm_text).spoken(""));
        }
        let description = match ringing_alarm {
            Some(alarm) if alarm.label.is_empty() => self.text_with_closing_time(self.t("wake_up")),
            Some(alarm) => self.text_with_closing_time(alarm.label.clone()),
            None => faint_text(self.t("scroll_the_hours_or_minutes_then")),
        };
        let change_buttons =
            [-60, -5, 5, 60].map(|minutes| self.time_step_button(minutes, &format!("new:{minutes}")));
        let preset_chip = |minutes: u16| {
            let is_set = ringing_alarm.is_none() && self.new_alarm.minutes == minutes;
            let (spoken, action) = (date_time_format.time_of_day(minutes), format!("newTime:{minutes}"));
            // The AM is left out, because all of these times are in the morning and five buttons with AM are
            // too wide.
            let label = spoken.split(' ').next().unwrap_or_default().to_owned();
            Node::from(Kind::Chip { plain: false, label, icon: String::new(), on: is_set, action })
                .spoken(spoken)
        };
        let preset_chips = [360, 390, 420, 450, 480].map(preset_chip);
        let buttons = if ringing_alarm.is_some() {
            vec![
                button(
                    self.texts.t("snooze_min", &[("n", self.snooze_minutes.to_string().into())]),
                    "snooze",
                    "again",
                ),
                main_button(self.t("stop"), "check", "stop").id("main"),
            ]
        } else {
            let time_field = Kind::TimeField { label: String::new(), minutes, action: "newTime".into() };
            let daily_chip = Kind::Chip {
                plain: false,
                label: self.t("every_day"),
                icon: "repeat".into(),
                on: self.new_alarm.is_daily,
                action: "newDaily".into(),
            };
            vec![
                Node::from(time_field).id("time").spoken(self.t("alarm")),
                Node::from(daily_chip).id("daily"),
                main_button(String::new(), "plus", "addAlarm").id("main").spoken(self.t("add_the_alarm")),
            ]
        };
        vec![
            line(0.0, time_parts),
            description,
            line(1.0, change_buttons.into()),
            line(1.0, preset_chips.into()),
            line(2.0, buttons),
        ]
    }

    fn alarm_list(&self, date_time_format: &DateTimeFormat) -> Vec<Node> {
        let alarms = &self.alarms.0;
        if alarms.is_empty() {
            return vec![Kind::Separator.into(), faint_text(self.t("no_alarms_yet"))];
        }
        let alarm_row = |alarm: &Alarm| {
            let Alarm { id, daily, .. } = alarm;
            let time = date_time_format.time_of_day(alarm.minutes);
            let is_ringing = self.ringing_alarms.iter().any(|ringing_alarm| ringing_alarm.id == *id);
            let state_text =
                if is_ringing { self.t("ringing") } else { self.alarm_state_text(alarm, date_time_format) };
            let spoken_state = if is_ringing {
                state_text.clone()
            } else {
                self.spoken_alarm_state(alarm, date_time_format)
            };
            let (name, description) = if alarm.label.is_empty() {
                (time.clone(), state_text)
            } else {
                (format!("{time}, {}", alarm.label), format!("{}  ·  {state_text}", alarm.label))
            };
            let is_on = alarm.due_at().is_some();
            let icon = if is_on || is_ringing { "alarm" } else { "alarmOff" };
            let toggle = Kind::Toggle {
                label: time.clone(),
                icon: icon.into(),
                on: is_on,
                action: format!("turn:{id}"),
            };
            let daily_name = format!("{time}, {}", self.t("every_day"));
            let parts = vec![
                Node::from(toggle).id(format!("turn:{id}")).grow().spoken(name).spoken_details(spoken_state),
                icon_chip("repeat", daily_name, *daily, format!("daily:{id}")),
                button(String::new(), "close", &format!("delete:{id}"))
                    .id(format!("delete:{id}"))
                    .spoken(format!("{time}, {}", self.t("delete"))),
            ];
            let color = if is_ringing { "error" } else { "textFaint" };
            // A screen reader has already read this with the switch.
            let description_line = text(description, TextSize::Small, color).spoken("");
            column(0.0, vec![line(2.0, parts), description_line]).id(format!("alarm:{id}"))
        };
        let count_text = self.texts.t("alarms", &[("count", alarms.len().into())]);
        let list = column(2.0, alarms.iter().map(alarm_row).collect());
        let list = if alarms.len() > 4 { scrollable(12, list).id("list") } else { list };
        vec![Kind::Separator.into(), faint_text(count_text), list]
    }

    /// Describes when an alarm rings, such as "tomorrow · in 8 h 5 min", "snoozed until 07:35" or "off".
    fn alarm_state_text(&self, alarm: &Alarm, date_time_format: &DateTimeFormat) -> String {
        if let Some(snoozed_until) = alarm.snoozed {
            return self.texts.t("snoozed_until", &[("time", date_time_format.time(snoozed_until).into())]);
        }
        if !alarm.on {
            return self.t(if alarm.daily { "every_day_off" } else { "off" });
        }
        let day_text = self.alarm_day(alarm, date_time_format);
        // Counts from the start of this minute, because that is what the clock shows.
        let minutes_left = (alarm.at - self.now + 59_999).div_euclid(60_000).max(0) as usize;
        let time_left = if minutes_left < 60 {
            self.texts.t("duration_min", &[("minutes", minutes_left.into())])
        } else {
            let values = [("hours", (minutes_left / 60).into()), ("minutes", (minutes_left % 60).into())];
            self.texts.t("duration_h_min", &values)
        };
        format!("{day_text} · {}", self.texts.t("in", &[("until_text", time_left.into())]))
    }

    /// Returns the day of an alarm, such as "tomorrow" or "every day".
    fn alarm_day(&self, alarm: &Alarm, date_time_format: &DateTimeFormat) -> String {
        match days_ahead(alarm.at, self.now) {
            _ if alarm.daily => self.t("every_day"),
            0 => self.t("today"),
            1 => self.t("tomorrow"),
            _ => date_time_format.date_without_year_at(alarm.at),
        }
    }

    /// Describes when an alarm rings for a screen reader. It already says whether the alarm is on, and the
    /// time that is left would be read again every minute. It is empty for one that is off and rings once.
    fn spoken_alarm_state(&self, alarm: &Alarm, date_time_format: &DateTimeFormat) -> String {
        match alarm.snoozed {
            Some(_) => self.alarm_state_text(alarm, date_time_format),
            None if alarm.on || alarm.daily => self.alarm_day(alarm, date_time_format),
            None => String::new(),
        }
    }

    fn view(&self, root: Node, focus: Option<&str>) -> View {
        View {
            root,
            title: self.t("pill_name"),
            width: CardWidth::S,
            style: Style::Panel,
            focus: focus.map(Into::into),
        }
    }
}

/// Returns what a screen reader says about the timer: when it ends while it runs, and otherwise its time. The
/// time that is left would be read again every second.
pub fn spoken_timer(texts: &Texts, date_time_format: &DateTimeFormat, timer: &Timer, now: i64) -> String {
    let name = texts.t("timer", &[]);
    match timer.state {
        TimerState::Running { ends_at_ms: ends } => {
            format!("{name}, {}", texts.t("ends_at", &[("time", date_time_format.time(ends).into())]))
        }
        _ => format!("{name} {}", padded_minutes_and_seconds(timer.seconds_left(now))),
    }
}

fn time_digits(digits: String, color: &str) -> Node {
    bold_text(digits, TextSize::Display, color)
}

fn faint_text(content: String) -> Node {
    text(content, TextSize::Small, "textFaint")
}

fn icon_and_text(icon: &str, text: String, color: Option<&str>) -> Node {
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
        let (texts, date_time_format) =
            (load_texts(&surroundings), DateTimeFormat::new(&surroundings, &Settings::new()));
        let spoken_at =
            |state, now| spoken_timer(&texts, &date_time_format, &Timer { set_seconds: 300, state }, now);
        let running = TimerState::Running { ends_at_ms: 300_000 };
        assert_eq!(spoken_at(running, 1_000), spoken_at(running, 2_000));
        assert!(spoken_at(running, 1_000).starts_with("Timer, ends at "));
        assert_eq!(spoken_at(TimerState::Ready, 0), "Timer 05:00");
    }
}
