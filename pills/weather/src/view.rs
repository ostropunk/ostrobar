//! What the pill shows: the tab, and the card with the weather now, the next hours and the week.

use crate::{
    fetch::Trouble,
    forecast::{Day, Forecast, Hour},
    service::Service,
    symbol::Symbol,
};
use jiff::{civil::Date, tz::TimeZone};
use ostrobar_pill::{
    Clock, Sun, Texts, Units,
    parts::{
        bold_text, button, capitalize, column, column_aligned, glyph, line, line_aligned, pressable,
        small_text, text,
    },
    texts::join_filled,
};
use ostrobar_protocol::{
    drawing::{Fill, Paint, Shape},
    look::{Align, CardWidth, Color, TextSize},
    node::{Kind, Node},
    view::{Style, View},
};

/// Less rain than this in an hour isn't shown, in millimetres.
const DRY_HOUR: f64 = 0.05;
/// Less rain than this in a day isn't shown, in millimetres.
const DRY_DAY: f64 = 0.1;
/// A chance of rain below this isn't shown, in per cent.
const UNLIKELY: f64 = 20.0;

pub enum Place<'a> {
    /// The bar hasn't told the place yet.
    Coming,
    /// The place can't be read.
    Unknown,
    Named(&'a str),
}

/// Everything that the views depend on.
pub struct Now<'a> {
    pub words: &'a Texts,
    pub clock: Clock,
    pub units: Units,
    pub place: Place<'a>,
    pub service: Service,
    /// The model, for Open-Meteo. Empty for its usual one and for other services.
    pub model: &'a str,
    pub forecast: Option<Forecast>,
    /// Why the latest fetch failed, if it did.
    pub trouble: Option<Trouble>,
}

impl Now<'_> {
    fn t(&self, key: &str) -> String {
        self.words.t(key, &[])
    }

    pub fn tab(&self) -> View {
        let (icon, color, said, text_color, spoken) = match &self.forecast {
            Some(Forecast { now: Hour { step, night }, .. }) => {
                let temperature = self.units.temperature(step.temperature);
                let spoken = join_filled([self.weather(step.symbol), temperature.clone()], ", ");
                (step.symbol.icon(*night), step.symbol.color(*night), temperature, "text", spoken)
            }
            None => {
                let color = if self.trouble.is_some() { "textFaint" } else { "text" };
                ("weatherCloudy", "textFaint", "–".into(), color, self.why_none())
            }
        };
        let pair =
            line(1.5, vec![glyph(icon, TextSize::Body, color), text(said, TextSize::Body, text_color)]);
        self.view(pair.spoken(spoken))
    }

    /// Returns the weather in words, or an empty text if it isn't known.
    fn weather(&self, symbol: Symbol) -> String {
        if symbol.number() == 0 { String::new() } else { self.t(&format!("symbol.{}", symbol.number())) }
    }

    fn service(&self) -> String {
        let title = self.service.title();
        if self.model.is_empty() { title.into() } else { format!("{title} · {}", self.model) }
    }

    /// Returns why there is no forecast to show.
    fn why_none(&self) -> String {
        let name = ("provider_name", self.service.title().into());
        match (&self.place, self.trouble) {
            (Place::Coming, _) => self.t("loading"),
            (Place::Unknown, _) => self.t("no_place"),
            (Place::Named(place), Some(Trouble::Outside)) => {
                self.words.t("has_no_forecast_for_choose_another", &[name, ("place", (*place).into())])
            }
            (_, Some(_)) => self.words.t("can_t_be_reached", &[name]),
            (_, None) => self.t("loading"),
        }
    }

    pub fn card(&self) -> View {
        let mut rows = Vec::new();
        if let Place::Named(place) = self.place {
            rows.push(self.heading(place));
        }
        if let Some(forecast) = &self.forecast {
            rows.push(self.now(forecast));
            if !forecast.hours.is_empty() {
                rows.extend([Kind::Separator.into(), self.hours(&forecast.hours)]);
            }
            if !forecast.days.is_empty() {
                rows.extend([Kind::Separator.into(), self.days(&forecast.days)]);
            }
            rows.extend(self.credits());
        } else {
            let color = Some(Color::theme("textSoft"));
            let why = self.why_none();
            rows.push(Kind::Text { text: why, size: TextSize::Body, color, bold: false, wrap: true }.into());
            if matches!(self.place, Place::Unknown) || self.trouble.is_some() {
                let change = button(self.t("change_place"), "mapMarker", "setup").id("setup");
                rows.push(line(0.0, vec![change]));
            }
        }
        self.view(column(2.0, rows))
    }

    /// Returns the heading, such as "Stockholm · SMHI". If a new forecast can't be fetched, it also says that
    /// this is an old one.
    fn heading(&self, place: &str) -> Node {
        let mut parts = vec![place.to_owned(), self.service()];
        parts.retain(|part| !part.is_empty());
        let old = self.forecast.is_some() && self.trouble.is_some();
        if old {
            parts.push(self.t("offline"));
        }
        let text = parts.join("  ·  ");
        let color = Some(Color::theme(if old { "error" } else { "textDim" }));
        let text = Kind::Text { text, size: TextSize::Body, color, bold: true, wrap: false };
        let place = Node::from(text).id("place").spoken(join_filled(parts, ", ")).grow();
        if self.forecast.is_none() {
            return place;
        }
        let change = button(String::new(), "mapMarker", "setup").id("setup");
        line(1.0, vec![place, change.spoken(self.t("change_place"))])
    }

    /// Returns the credits for the data from the user's own provider. One with a link opens its page.
    fn credits(&self) -> Option<Node> {
        let one = |(i, (said, link)): (usize, (&str, &str))| {
            let shown = small_text(said, "textFaint");
            if link.is_empty() { shown } else { pressable(shown, format!("credit:{i}"), said) }
        };
        let all: Vec<_> = self.service.credits().into_iter().enumerate().map(one).collect();
        (!all.is_empty()).then(|| column(0.5, all))
    }

    fn now(&self, forecast: &Forecast) -> Node {
        let Hour { step, night } = &forecast.now;
        let temperature = self.units.temperature(step.temperature);
        let weather = self.weather(step.symbol);
        let feels = self.units.temperature(step.feels());
        let feels = self.words.t("feels_like", &[("temp", feels.into())]);
        let spoken = join_filled([temperature.clone(), weather.clone(), feels.clone()], ", ");
        let mut middle = vec![
            column_aligned(
                0.5,
                Align::Start,
                vec![
                    bold_text(temperature, TextSize::Display, "text"),
                    text(weather, TextSize::Body, "text"),
                    text(feels, TextSize::Small, "textDim"),
                ],
            )
            .id("now")
            .spoken(spoken),
        ];
        middle.extend(self.sun(forecast.sun));

        let number = |n: f64| self.words.number(n, 1);
        let metres =
            |n: f64| self.words.t("metres_per_second", &[("count", ((n * 10.0).round() / 10.0).into())]);
        let point = compass(step.from);
        let mut wind = format!(
            "{} {}",
            self.words.t("wind_speed", &[("n", number(step.wind).into())]),
            self.t(&format!("compass.{point}"))
        );
        let mut wind_spoken = format!(
            "{}: {} {}",
            self.t("wind"),
            metres(step.wind),
            self.t(&format!("compass_spoken.{point}"))
        );
        if step.gust > step.wind + 2.0 {
            let gusts = |gust: String| self.words.t("gusts", &[("gust", gust.into())]);
            wind = format!("{wind}  ·  {}", gusts(format!("{:.0}", step.gust)));
            wind_spoken = join_filled([wind_spoken, gusts(metres(step.gust.round()))], ", ");
        }
        let rain = self.words.t("mm", &[("n", number(step.rain).into())]);
        let chance = self.percent(step.chance);
        let rain_spoken =
            join_filled([format!("{}: {chance}", self.t("rain")), self.millimetres(step.rain)], ", ");
        let humidity = step.humidity.round();
        let detail = |id: &str, icon: &str, shown: String, spoken: String| {
            let parts =
                vec![text(shown, TextSize::Small, "textSoft"), glyph(icon, TextSize::Small, "textDim")];
            line(1.5, parts).id(id).spoken(capitalize(&spoken))
        };
        let details = vec![
            detail("wind", "wind", wind, wind_spoken),
            detail("rain", "precipitation", format!("{chance}  ·  {rain}"), rain_spoken),
            detail(
                "humidity",
                "humidity",
                self.percent(humidity),
                self.words.t("humidity", &[("humidity", humidity.into())]),
            ),
        ];
        let parts = vec![
            // At the same height as the temperature.
            column_aligned(
                0.0,
                Align::Start,
                vec![glyph(step.symbol.icon(*night), TextSize::Display, step.symbol.color(*night))],
            ),
            column_aligned(1.0, Align::Start, middle).grow(),
            column_aligned(0.5, Align::End, details),
        ];
        line_aligned(3.0, Align::Start, parts)
    }

    fn sun(&self, sun: Sun) -> Option<Node> {
        // Where the sun stays up or down all day, there are no times to show.
        let Sun::Rises { rise, set } = sun else { return None };
        let (rise, set) = (self.clock.time(rise), self.clock.time(set));
        let values = [("sunrise", rise.as_str().into()), ("sunset", set.as_str().into())];
        let spoken = capitalize(&self.words.t("sunrise_sunset", &values));
        let parts = [("sunrise", rise), ("sunset", set)].map(|(icon, time)| {
            line(1.0, vec![glyph(icon, TextSize::Body, "textDim"), text(time, TextSize::Small, "textSoft")])
        });
        Some(line(2.0, parts.into()).id("sun").spoken(spoken))
    }

    fn percent(&self, number: f64) -> String {
        self.words.t("percent", &[("n", number.round().into())])
    }

    fn millimetres(&self, rain: f64) -> String {
        self.words.t("millimetres", &[("count", ((rain * 10.0).round() / 10.0).into())])
    }

    /// Returns the next hours. The keyboard stops at them once, and the arrow keys move between them.
    fn hours(&self, hours: &[Hour]) -> Node {
        let rains = hours.iter().any(|h| h.step.rain > DRY_HOUR);
        let likely = hours.iter().any(|h| h.step.chance >= UNLIKELY);
        let one = |(i, Hour { step, night }): (usize, &Hour)| {
            let temperature = self.units.temperature(step.temperature);
            let chance = if step.chance >= UNLIKELY { self.percent(step.chance) } else { String::new() };
            let rain = if step.rain > DRY_HOUR { step.rain } else { 0.0 };
            let spoken = join_filled(
                [
                    self.clock.time(step.at),
                    temperature.clone(),
                    self.weather(step.symbol),
                    if rain > 0.0 { self.millimetres(rain) } else { String::new() },
                    if chance.is_empty() { String::new() } else { format!("{} {chance}", self.t("rain")) },
                ],
                ", ",
            );
            let mut parts = vec![
                text(self.clock.hour(step.at, i == 0), TextSize::Tiny, "textDim"),
                glyph(step.symbol.icon(*night), TextSize::Title, step.symbol.color(*night)),
                text(temperature, TextSize::Small, "text"),
            ];
            if rains {
                parts.push(line(0.0, vec![bar(rain)]));
            }
            if likely {
                // A space takes the place of the number, so that all rows have the same height.
                let chance = if chance.is_empty() { " ".into() } else { chance };
                parts.push(text(chance, TextSize::Tiny, "blue"));
            }
            column_aligned(1.0, Align::Center, parts).id(format!("hour:{i}")).spoken(spoken)
        };
        let children: Vec<_> = hours.iter().enumerate().map(one).collect();
        let columns = u16::try_from(children.len()).unwrap_or(1);
        let grid = Kind::Grid { columns, gap: 0.0, children }.into();
        Kind::Group { current: "hour:0".into(), arrows: None, children: vec![grid] }.into()
    }

    /// Returns the days. Each has a bar for its temperatures, on a scale that is the same for the whole week.
    fn days(&self, days: &[Day]) -> Node {
        let low = days.iter().map(|d| d.low).fold(0.0, f64::min);
        let high = days.iter().map(|d| d.high).fold(1.0, f64::max);
        let one = |(i, day): (usize, &Day)| {
            let name = match i {
                0 => self.t("today"),
                1 => self.t("tomorrow"),
                _ => capitalize(&self.clock.weekday_and_day(noon(day.date))),
            };
            let [from, to] = [day.low, day.high].map(|t| self.units.temperature(t));
            let rain = if day.rain >= DRY_DAY { day.rain } else { 0.0 };
            let range = if from == to {
                to.clone()
            } else {
                self.words.t("to", &[("low", from.as_str().into()), ("high", to.as_str().into())])
            };
            let said = [
                self.weather(day.symbol),
                range,
                if rain > 0.0 { self.millimetres(rain) } else { String::new() },
            ];
            // A screen reader gets the weekday as a whole word.
            let when =
                if i < 2 { name.clone() } else { capitalize(&self.clock.format_date(day.date, "dddd d")) };
            let spoken = format!("{when}: {}", join_filled(said, ", "));
            let fallen = if rain > 0.0 {
                self.words.t("mm", &[("n", self.words.number(rain, 1).into())])
            } else {
                String::new()
            };
            let color = if i == 0 { "text" } else { "textSoft" };
            let parts = vec![
                if i == 0 {
                    bold_text(name, TextSize::Body, color)
                } else {
                    text(name, TextSize::Body, color)
                },
                column_aligned(
                    0.0,
                    Align::Center,
                    vec![glyph(day.symbol.icon(false), TextSize::Medium, day.symbol.color(false))],
                ),
                column_aligned(0.0, Align::End, vec![text(from, TextSize::Small, "textDim")]),
                range_of(day, low, high).grow(),
                text(to, TextSize::Small, "text"),
                column_aligned(0.0, Align::End, vec![text(fallen, TextSize::Small, "blue")]),
            ];
            line(2.0, parts).id(format!("day:{i}")).spoken(spoken)
        };
        Kind::Table { gap: 2.0, children: days.iter().enumerate().map(one).collect() }.into()
    }

    fn view(&self, root: Node) -> View {
        View { root, name: self.t("pill_name"), width: CardWidth::S, style: Style::Card, focus: None }
    }
}

/// Returns the middle of a day in the computer's time zone.
fn noon(date: Date) -> i64 {
    let at = date.at(12, 0, 0, 0).to_zoned_datetime(TimeZone::system());
    at.map_or(0, |at| at.timestamp().as_millisecond())
}

/// Returns which of the eight compass points a direction in degrees is nearest to.
fn compass(degrees: f64) -> &'static str {
    const POINTS: [&str; 8] = ["n", "ne", "e", "se", "s", "sw", "w", "nw"];
    POINTS[(degrees.rem_euclid(360.0) / 45.0).round() as usize % 8]
}

/// Draws a bar for how much falls in an hour.
fn bar(rain: f64) -> Node {
    let height = (rain as f32 * 8.0).clamp(2.0, 12.0);
    let shapes = if rain > 0.0 { vec![rounded(0.0, 12.0 - height, 8.0, height, "blue")] } else { Vec::new() };
    Node::from(Kind::Drawing { width: 8.0, height: 12.0, shapes, areas: Vec::new() }).spoken("")
}

/// Draws a bar from the day's lowest temperature to its highest, on the week's scale. The colour only repeats
/// what the numbers beside it say.
fn range_of(day: &Day, low: f64, high: f64) -> Node {
    const WIDTH: f32 = 100.0;
    let at = |t: f64| ((t - low) / (high - low).max(1.0)) as f32 * WIDTH;
    let width = (at(day.high) - at(day.low)).max(4.0);
    let color = if day.high <= 0.0 {
        "blue"
    } else if day.low >= 15.0 {
        "orange"
    } else {
        "aqua"
    };
    let shapes = vec![
        rounded(0.0, 0.0, WIDTH, 4.0, "bgHigh"),
        rounded(at(day.low).min(WIDTH - width), 0.0, width, 4.0, color),
    ];
    Node::from(Kind::Drawing { width: WIDTH, height: 4.0, shapes, areas: Vec::new() }).spoken("")
}

fn rounded(x: f32, y: f32, width: f32, height: f32, color: &str) -> Shape {
    let paint = Paint { fill: Some(Fill::Color(Color::theme(color))), ..Paint::default() };
    Shape::Rect { x, y, width, height, radius: 2.0, paint }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::forecast::Shown;
    use ostrobar_pill::{Settings, load_texts};
    use ostrobar_protocol::{check, message::Surroundings};

    /// 2026-11-25 14:40 UTC.
    const NOW: i64 = 1_795_617_600_000;

    fn views(language: &str, change: impl FnOnce(&mut Now)) -> [View; 2] {
        let surroundings =
            Surroundings { language: language.into(), locale: "sv_SE".into(), ..Surroundings::default() };
        let words = load_texts(&surroundings);
        let steps = crate::service::sample().unwrap_or_default();
        let mut now = Now {
            words: &words,
            clock: Clock::new(&surroundings, &Settings::new()),
            units: Units::default(),
            place: Place::Named("Stockholm"),
            service: Service::SMHI,
            model: "",
            forecast: Forecast::new(
                &steps,
                (59.33, 18.07),
                NOW,
                &TimeZone::UTC,
                Shown { hours: 12, days: 7 },
            ),
            trouble: None,
        };
        change(&mut now);
        let views = [now.tab(), now.card()];
        for view in &views {
            assert_eq!(check::view(view), check::Report::default());
        }
        views
    }

    /// Collects everything that a screen reader says for a node.
    fn said(node: &Node, into: &mut Vec<String>) {
        match (&node.spoken, &node.kind) {
            (Some(spoken), _) => into.push(spoken.clone()),
            (None, Kind::Text { text, .. }) => into.push(text.clone()),
            _ => node.children().iter().for_each(|child| said(child, into)),
        }
    }

    fn all_said(view: &View) -> Vec<String> {
        let mut all = Vec::new();
        said(&view.root, &mut all);
        all
    }

    #[test]
    fn each_part_is_said_as_one_in_whole_words() {
        let [tab, card] = views("sv", |_| {});
        assert!(tab.root.is_whole());
        let said = all_said(&card);
        // The place and the button that changes it, now, the sun, three details, twelve hours and seven days.
        assert_eq!(said.len(), 2 + 1 + 1 + 3 + 12 + 7, "{said:#?}");
        assert_eq!(said[0], "Stockholm, SMHI");
        assert!(said.iter().all(|words| !words.contains('.')), "a decimal comma: {said:#?}");
        assert!(said[4].starts_with("Vind: ") && said[4].contains("per sekund"), "{}", said[4]);
        assert!(said[19].starts_with("Idag: ") && said[19].contains(" till "), "{}", said[19]);
        assert!(said.iter().all(|words| !words.contains(" mm") && !words.contains("m/s")), "{said:#?}");
    }

    #[test]
    fn without_a_forecast_it_says_why() {
        let why = |change: fn(&mut Now)| {
            let [tab, card] = views("en", |now| {
                now.forecast = None;
                change(now);
            });
            (all_said(&tab).join(" "), all_said(&card).pop().unwrap_or_default())
        };
        let both = |text: &str| (text.to_owned(), text.to_owned());
        assert_eq!(why(|_| {}), both("Loading…"));
        assert_eq!(why(|now| now.place = Place::Coming), both("Loading…"));
        assert!(why(|now| now.place = Place::Unknown).1.contains("keyring"));
        assert_eq!(why(|now| now.trouble = Some(Trouble::Away)), both("SMHI can't be reached"));
        assert!(why(|now| now.trouble = Some(Trouble::Outside)).0.contains("no forecast for Stockholm"));
        let [_, old] = views("en", |now| now.trouble = Some(Trouble::Away));
        assert_eq!(all_said(&old)[0], "Stockholm, SMHI, offline");
    }

    #[test]
    fn the_wind_has_eight_points() {
        let points = [0.0, 22.0, 23.0, 180.0, 337.0, 338.0, 360.0, -90.0].map(compass);
        assert_eq!(points, ["n", "n", "ne", "s", "nw", "n", "n", "w"]);
    }
}
