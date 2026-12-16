//! What's shown: the tab, and the timer's panel.

use crate::timer::{State, Timer, said};
use ostrobar_pill::{Clock, Words};
use ostrobar_protocol::{
    look::{Align, CardWidth, Color, TextSize},
    node::{Kind, Node},
    view::{Style, View},
};

/// All that what's shown depends on.
pub struct Now<'a> {
    pub words: &'a Words,
    pub timer: &'a Timer,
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

    pub fn tab(&self, clock: Clock) -> View {
        let mut parts = vec![pair("clock", clock.time(self.now), None)];
        if self.timer.state != State::Ready {
            let (color, icon) = looks(self.timer.state);
            let left = said(self.timer.left(self.now));
            let spoken = format!("{} {left}, {}", self.t("timer"), self.how(clock));
            let color = if self.dimmed { "textFaint" } else { color };
            parts.push(pair(icon, left, Some(color)).spoken(spoken));
        }
        self.view(line(2.0, parts), None)
    }

    /// How it's going, in words.
    fn how(&self, clock: Clock) -> String {
        match self.timer.state {
            State::Ready => self.t("scroll_on_the_minutes_or_seconds"),
            State::Running { ends } => self.words.t("ends_at", &[("time", clock.time(ends).into())]),
            State::Paused { .. } => self.t("paused"),
            State::Rang => self.t("time_s_up"),
        }
    }

    pub fn panel(&self, clock: Clock) -> View {
        let left = self.timer.left(self.now);
        let (color, _) = looks(self.timer.state);
        let digits = |text: String| {
            Node::from(Kind::Text {
                text,
                size: TextSize::Display,
                color: Some(Color::theme(color)),
                bold: true,
                wrap: false,
            })
        };
        // (read as one)
        let time = vec![
            digits(format!("{:02}", left / 60)).id("minutes").wheel("wheel:60").spoken(format!(
                "{} {}",
                self.t("timer"),
                said(left)
            )),
            digits(":".into()).spoken(""),
            digits(format!("{:02}", left % 60)).id("seconds").wheel("wheel:1").spoken(""),
        ];
        let mut how = self.how(clock);
        if let Some(until) = self.rings {
            let seconds = (until - self.now + 999).div_euclid(1000).max(0);
            let closes = self.words.t("closes_in_s", &[("seconds_left", (seconds as f64).into())]);
            how = format!("{how}  ·  {closes}");
        }
        let faint = Some(Color::theme("textFaint"));
        let how = Kind::Text { text: how, size: TextSize::Small, color: faint, bold: false, wrap: false };

        let mut change = vec![button(self.t("clear"), "", "clear")];
        for minutes in [-5_i64, -1, 1, 5] {
            let (sign, word) = if minutes > 0 { ("+", "shift.more") } else { ("−", "shift.less") };
            let count = minutes.abs() as f64;
            let label = format!("{sign}{}", self.words.t("minutes_short", &[("n", count.into())]));
            let spoken = format!("{} {}", self.words.t("minutes", &[("count", count.into())]), self.t(word));
            change.push(button(label, "", &format!("add:{}", minutes * 60)).spoken(spoken));
        }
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
        let rows = vec![line(0.0, time), how.into(), line(1.0, change), line(1.0, presets), line(2.0, last)];
        self.view(Kind::Column { gap: 3.0, align: Align::Center, children: rows }.into(), Some("main"))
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
