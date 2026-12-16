//! What's shown: the tab, and the panel with the timer and the alarms.

use crate::{
    alarms::{Alarm, Alarms},
    timer::{State, Timer, said},
};
use ostrobar_pill::{Clock, Words, days_ahead};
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

/// The alarm that's being made.
#[derive(Debug, Clone, Copy)]
pub struct New {
    pub minutes: u16,
    pub daily: bool,
}

/// All that what's shown depends on.
pub struct Now<'a> {
    pub words: &'a Words,
    pub page: Page,
    pub timer: &'a Timer,
    pub alarms: &'a Alarms,
    /// Those that ring now.
    pub ringing: &'a [Alarm],
    pub new: New,
    pub now: i64,
    /// Until when it rings, if it does.
    pub rings: Option<i64>,
    /// Ringing, its sign comes and goes.
    pub dimmed: bool,
}

/// What the timer is at: a colour and an icon, so never by colour alone.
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
            let left = said(self.timer.left(self.now));
            let spoken = format!("{} {left}, {}", self.t("timer"), self.how(clock));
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

    /// "Alarm 07:00".
    fn alarm(&self, time: &str) -> String {
        self.words.t("alarm_2", &[("time", time.into())])
    }

    /// How it's going, in words.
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
        let mut all = vec![column(3.0, Align::Center, rows)];
        all.extend(under);
        self.view(column(2.0, Align::Fill, all), Some("main"))
    }

    /// Until it closes by itself, while it rings.
    fn closes(&self, text: String) -> String {
        let Some(until) = self.rings else { return text };
        let seconds = (until - self.now + 999).div_euclid(1000).max(0);
        let closes = self.words.t("closes_in_s", &[("seconds_left", (seconds as f64).into())]);
        format!("{text}  ·  {closes}")
    }

    fn timer_page(&self, clock: &Clock) -> Vec<Node> {
        let left = self.timer.left(self.now);
        let (color, _) = looks(self.timer.state);
        // (read as one)
        let time = vec![
            digits(format!("{:02}", left / 60), color).id("minutes").wheel("wheel:60").spoken(format!(
                "{} {}",
                self.t("timer"),
                said(left)
            )),
            digits(":".into(), color).spoken(""),
            digits(format!("{:02}", left % 60), color).id("seconds").wheel("wheel:1").spoken(""),
        ];
        let mut how = self.how(clock);
        if self.timer.state == State::Rang {
            how = self.closes(how);
        }
        let mut change = vec![button(self.t("clear"), "", "clear")];
        change.extend([-5, -1, 1, 5].map(|minutes| self.more(minutes, &format!("add:{}", minutes * 60))));
        let ready = self.timer.state == State::Ready;
        let preset = |minutes: &i64| {
            let on = ready && self.timer.set == minutes * 60;
            let spoken = self.words.t("minutes", &[("count", (*minutes as f64).into())]);
            let action = format!("set:{}", minutes * 60);
            Node::from(Kind::Chip { label: minutes.to_string(), icon: String::new(), on, action })
                .spoken(spoken)
        };
        let presets = [1, 3, 5, 10, 15, 25, 45, 60].iter().map(preset).collect();

        // ("main": the keyboard stays on it, whatever it does now)
        let last = if self.timer.state == State::Rang {
            vec![button(self.t("restart"), "restart", "again"), main(self.t("stop"), "check", "stop")]
        } else if self.timer.ends().is_some() {
            vec![button(self.t("reset"), "restart", "reset"), main(self.t("pause"), "pause", "pause")]
        } else {
            vec![button(self.t("reset"), "restart", "reset"), main(self.t("start"), "play", "start")]
        };
        vec![line(0.0, time), faint(how), line(1.0, change), line(1.0, presets), line(2.0, last)]
    }

    /// "+5m", in whole words for who hears it.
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
            None => self.t("scroll_the_hours_or_minutes_then"),
        };
        let change = [-60, -5, 5, 60].map(|minutes| self.more(minutes, &format!("new:{minutes}")));
        let preset = |minutes: u16| {
            let on = rings.is_none() && self.new.minutes == minutes;
            let (spoken, action) = (clock.time_of_day(minutes), format!("newTime:{minutes}"));
            // (they're all in the morning, and five with AM are too wide)
            let label = spoken.split(' ').next().unwrap_or_default().to_owned();
            Node::from(Kind::Chip { label, icon: String::new(), on, action }).spoken(spoken)
        };
        let presets = [360, 390, 420, 450, 480].map(preset);
        let last = if rings.is_some() {
            vec![button(self.t("snooze_5_min_2"), "snooze", "again"), main(self.t("stop"), "check", "stop")]
        } else {
            let field = Kind::TimeField { label: String::new(), minutes, action: "newTime".into() };
            let daily = Kind::Chip {
                label: self.t("every_day"),
                icon: "repeat".into(),
                on: self.new.daily,
                action: "newDaily".into(),
            };
            vec![
                Node::from(field).id("time").spoken(self.t("alarm")),
                Node::from(daily).id("daily"),
                main(String::new(), "plus", "addAlarm").spoken(self.t("add_the_alarm")),
            ]
        };
        vec![
            line(0.0, time),
            faint(how),
            line(1.0, change.into()),
            line(1.0, presets.into()),
            line(2.0, last),
        ]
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
            let how = if alarm.label.is_empty() { how } else { format!("{}  ·  {how}", alarm.label) };
            let on = alarm.due().is_some();
            let icon = if on || rings { "alarm" } else { "alarmOff" };
            let toggle =
                Kind::Toggle { label: time.clone(), icon: icon.into(), on, action: format!("turn:{id}") };
            let repeat = Kind::Chip {
                label: String::new(),
                icon: "repeat".into(),
                on: *daily,
                action: format!("daily:{id}"),
            };
            let parts = vec![
                Node::from(toggle).id(format!("turn:{id}")).grow().spoken(format!("{time}, {how}")),
                Node::from(repeat)
                    .id(format!("daily:{id}"))
                    .spoken(format!("{time}, {}", self.t("every_day"))),
                button(String::new(), "close", &format!("delete:{id}"))
                    .id(format!("delete:{id}"))
                    .spoken(format!("{time}, {}", self.t("delete"))),
            ];
            let color = if rings { "error" } else { "textFaint" };
            // (said with the time already)
            let how = small(how, color).spoken("");
            column(0.0, Align::Fill, vec![line(2.0, parts), how]).id(format!("alarm:{id}"))
        };
        let count = self.words.t("alarms", &[("count", alarms.len().into())]);
        let list = column(2.0, Align::Fill, alarms.iter().map(one).collect());
        let list = if alarms.len() > 4 {
            Node::from(Kind::Scroll { rows: 12, child: Box::new(list) }).id("list")
        } else {
            list
        };
        vec![Kind::Separator.into(), faint(count), list]
    }

    /// "tomorrow · in 8 h 5 min", "snoozed until 07:35", "off".
    fn describe(&self, alarm: &Alarm, clock: &Clock) -> String {
        if let Some(until) = alarm.snoozed {
            return self.words.t("snoozed_until", &[("time", clock.time(until).into())]);
        }
        if !alarm.on {
            return self.t(if alarm.daily { "every_day_off" } else { "off" });
        }
        let day = match days_ahead(alarm.at, self.now) {
            _ if alarm.daily => self.t("every_day"),
            0 => self.t("today"),
            1 => self.t("tomorrow"),
            _ => clock.short_date(alarm.at),
        };
        // (as the clock shows it: from this minute, not from within it)
        let minutes = (alarm.at - self.now + 59_999).div_euclid(60_000).max(0) as usize;
        let until = if minutes < 60 {
            self.words.t("duration_min", &[("minutes", minutes.into())])
        } else {
            let parts = [("hours", (minutes / 60).into()), ("minutes", (minutes % 60).into())];
            self.words.t("duration_h_min", &parts)
        };
        format!("{day} · {}", self.words.t("in", &[("until_text", until.into())]))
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

fn digits(text: String, color: &str) -> Node {
    let color = Some(Color::theme(color));
    Kind::Text { text, size: TextSize::Display, color, bold: true, wrap: false }.into()
}

fn small(text: String, color: &str) -> Node {
    let color = Some(Color::theme(color));
    Kind::Text { text, size: TextSize::Small, color, bold: false, wrap: false }.into()
}

fn faint(text: String) -> Node {
    small(text, "textFaint")
}

fn column(gap: f32, align: Align, children: Vec<Node>) -> Node {
    Kind::Column { gap, align, children }.into()
}

fn pair(icon: &str, text: String, color: Option<&str>) -> Node {
    let color = color.map(Color::theme);
    let glyph = Kind::Glyph { icon: icon.into(), size: TextSize::Body, color: color.clone() }.into();
    let text = Kind::Text { text, size: TextSize::Body, color, bold: false, wrap: false }.into();
    line(1.0, vec![glyph, text])
}

fn line(gap: f32, children: Vec<Node>) -> Node {
    Kind::Line { gap, align: Align::Center, wrap: false, children }.into()
}

fn button(label: String, icon: &str, action: &str) -> Node {
    Kind::Button { label, icon: icon.into(), action: action.into(), accent: false }.into()
}

fn main(label: String, icon: &str, action: &str) -> Node {
    Node::from(Kind::Button { label, icon: icon.into(), action: action.into(), accent: true }).id("main")
}
