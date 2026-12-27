//! What the pill shows: the tab, and the card with the weather now, the next hours and the week.

use crate::{
    fetch::FetchProblem,
    forecast::{Day, Forecast, Hour},
    provider::WeatherProvider,
    symbol::Symbol,
};
use jiff::{civil::Date, tz::TimeZone};
use ostrobar_pill::{
    DateTimeFormat, SunTimes, Texts, Units,
    elements::{
        bold_text, button, capitalize, column, column_aligned, glyph, line, line_aligned, pressable,
        small_wrapped_text, text,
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
const MIN_HOUR_RAIN_MM: f64 = 0.05;
/// Less rain than this in a day isn't shown, in millimetres.
const MIN_DAY_RAIN_MM: f64 = 0.1;
/// A chance of rain below this isn't shown, in per cent.
const MIN_CHANCE_PERCENT: f64 = 20.0;

pub enum BarLocation<'a> {
    /// The bar hasn't told the place yet.
    Loading,
    /// The place can't be read.
    Unknown,
    Named(&'a str),
}

/// Everything that the views depend on.
pub struct ViewData<'a> {
    pub texts: &'a Texts,
    pub date_time_format: DateTimeFormat,
    pub units: Units,
    pub place: BarLocation<'a>,
    pub provider: WeatherProvider,
    /// The model, for Open-Meteo. Empty for its usual one and for other services.
    pub model: &'a str,
    pub forecast: Option<Forecast>,
    /// Why the latest fetch failed, if it did.
    pub problem: Option<FetchProblem>,
    /// When the forecast was fetched, if it is old.
    pub old_since: Option<i64>,
}

impl ViewData<'_> {
    fn t(&self, key: &str) -> String {
        self.texts.t(key, &[])
    }

    pub fn tab(&self) -> View {
        let (icon, color, label, text_color, spoken) = match &self.forecast {
            Some(Forecast { now: Hour { step, is_night }, .. }) => {
                let temperature = self.units.format_temperature(step.temperature);
                let age = self.age_text().unwrap_or_default();
                let color = if age.is_empty() { "text" } else { "textFaint" };
                let spoken = join_filled([self.weather_text(step.symbol), temperature.clone(), age], ", ");
                (step.symbol.icon(*is_night), step.symbol.color(*is_night), temperature, color, spoken)
            }
            None => {
                let color = if self.problem.is_some() { "textFaint" } else { "text" };
                ("weatherCloudy", "textFaint", "–".into(), color, self.no_forecast_reason())
            }
        };
        let icon_and_text =
            line(1.5, vec![glyph(icon, TextSize::Body, color), text(label, TextSize::Body, text_color)]);
        self.view(icon_and_text.spoken(spoken))
    }

    /// Returns the weather in words, or an empty text if it isn't known.
    fn weather_text(&self, symbol: Symbol) -> String {
        if symbol.number() == 0 { String::new() } else { self.t(&format!("symbol.{}", symbol.number())) }
    }

    fn provider_text(&self) -> String {
        let title = self.provider.name();
        if self.model.is_empty() { title.into() } else { format!("{title} · {}", self.model) }
    }

    /// Returns why there is no forecast to show.
    fn no_forecast_reason(&self) -> String {
        let provider_name = ("provider_name", self.provider.name().into());
        match (&self.place, self.problem) {
            (BarLocation::Loading, _) => self.t("loading"),
            (BarLocation::Unknown, _) => self.t("no_place"),
            (BarLocation::Named(place), Some(FetchProblem::OutsideArea)) => self
                .texts
                .t("has_no_forecast_for_choose_another", &[provider_name, ("place", (*place).into())]),
            (_, Some(_)) => self.texts.t("can_t_be_reached", &[provider_name]),
            (_, None) => self.t("loading"),
        }
    }

    pub fn card(&self) -> View {
        let mut rows = Vec::new();
        if let BarLocation::Named(place) = self.place {
            rows.push(self.heading(place));
        }
        if let Some(forecast) = &self.forecast {
            rows.push(self.now_section(forecast));
            if !forecast.hours.is_empty() {
                rows.extend([Kind::Separator.into(), self.hours_section(&forecast.hours)]);
            }
            if !forecast.days.is_empty() {
                rows.extend([Kind::Separator.into(), self.days_section(&forecast.days)]);
            }
            rows.extend(self.credit_lines());
        } else {
            let color = Some(Color::theme("textSoft"));
            let reason = self.no_forecast_reason();
            rows.push(
                Kind::Text { text: reason, size: TextSize::Body, color, bold: false, wrap: true }.into(),
            );
            if matches!(self.place, BarLocation::Unknown) || self.problem.is_some() {
                let change_button = button(self.t("change_place"), "mapMarker", "setup").id("setup");
                rows.push(line(0.0, vec![change_button]));
            }
        }
        self.view(column(2.0, rows))
    }

    /// Says when an old forecast was fetched. Returns None if it isn't old.
    fn age_text(&self) -> Option<String> {
        let time = self.date_time_format.received_time(self.old_since?);
        Some(self.texts.t("fetched", &[("time", time.into())]))
    }

    /// Returns the heading, such as "Stockholm · SMHI". It also says if a new forecast can't be fetched, and if this is an
    /// old one.
    fn heading(&self, place: &str) -> Node {
        let mut parts = vec![place.to_owned(), self.provider_text()];
        parts.retain(|part| !part.is_empty());
        let is_offline = self.forecast.is_some() && self.problem.is_some();
        let age = self.age_text().filter(|_| self.forecast.is_some());
        let color = match (is_offline, &age) {
            (true, _) => "error",
            (false, Some(_)) => "warning",
            (false, None) => "textDim",
        };
        parts.extend(is_offline.then(|| self.t("offline")).into_iter().chain(age));
        let label = parts.join("  ·  ");
        let color = Some(Color::theme(color));
        let heading = Kind::Text { text: label, size: TextSize::Body, color, bold: true, wrap: false };
        let place_node = Node::from(heading).id("place").spoken(join_filled(parts, ", ")).grow();
        if self.forecast.is_none() {
            return place_node;
        }
        let change_button = button(String::new(), "mapMarker", "setup").id("setup");
        line(1.0, vec![place_node, change_button.spoken(self.t("change_place"))])
    }

    /// Returns the credits for the data. One with a link opens its page.
    fn credit_lines(&self) -> Option<Node> {
        let credit_line = |(i, (credit, link)): (usize, (String, &str))| {
            let label = small_wrapped_text(credit.as_str(), "textFaint");
            if link.is_empty() { label } else { pressable(label, format!("credit:{i}"), credit) }
        };
        let lines: Vec<_> =
            self.provider.credits(self.texts).into_iter().enumerate().map(credit_line).collect();
        (!lines.is_empty()).then(|| column(0.5, lines))
    }

    fn now_section(&self, forecast: &Forecast) -> Node {
        let Hour { step, is_night } = &forecast.now;
        let temperature = self.units.format_temperature(step.temperature);
        let weather = self.weather_text(step.symbol);
        let feels_like = self.units.format_temperature(step.feels_like());
        let feels_text = self.texts.t("feels_like", &[("temp", feels_like.into())]);
        let spoken = join_filled([temperature.clone(), weather.clone(), feels_text.clone()], ", ");
        let mut middle_rows = vec![
            column_aligned(
                0.5,
                Align::Start,
                vec![
                    bold_text(temperature, TextSize::Display, "text"),
                    text(weather, TextSize::Body, "text"),
                    text(feels_text, TextSize::Small, "textDim"),
                ],
            )
            .id("now")
            .spoken(spoken),
        ];
        middle_rows.extend(self.sun_line(forecast.sun));

        let one_decimal = |n: f64| self.texts.format_number(n, 1);
        let metres_per_second =
            |n: f64| self.texts.t("metres_per_second", &[("count", ((n * 10.0).round() / 10.0).into())]);
        let direction = compass_point(step.from);
        let mut wind = format!(
            "{} {}",
            self.texts.t("wind_speed", &[("n", one_decimal(step.wind).into())]),
            self.t(&format!("compass.{direction}"))
        );
        let mut wind_spoken = format!(
            "{}: {} {}",
            self.t("wind"),
            metres_per_second(step.wind),
            self.t(&format!("compass_spoken.{direction}"))
        );
        if step.gust > step.wind + 2.0 {
            let gusts_text = |gust: String| self.texts.t("gusts", &[("gust", gust.into())]);
            wind = format!("{wind}  ·  {}", gusts_text(format!("{:.0}", step.gust)));
            wind_spoken = join_filled([wind_spoken, gusts_text(metres_per_second(step.gust.round()))], ", ");
        }
        let rain_text = self.texts.t("mm", &[("n", one_decimal(step.rain).into())]);
        let chance_text = self.percent_text(step.chance);
        let rain_spoken = join_filled(
            [format!("{}: {chance_text}", self.t("rain")), self.millimetres_text(step.rain)],
            ", ",
        );
        let humidity = step.humidity.round();
        let detail_line = |id: &str, icon: &str, label: String, spoken: String| {
            let parts =
                vec![text(label, TextSize::Small, "textSoft"), glyph(icon, TextSize::Small, "textDim")];
            line(1.5, parts).id(id).spoken(capitalize(&spoken))
        };
        let details = vec![
            detail_line("wind", "wind", wind, wind_spoken),
            detail_line("rain", "precipitation", format!("{chance_text}  ·  {rain_text}"), rain_spoken),
            detail_line(
                "humidity",
                "humidity",
                self.percent_text(humidity),
                self.texts.t("humidity", &[("humidity", humidity.into())]),
            ),
        ];
        let parts = vec![
            // At the same height as the temperature.
            column_aligned(
                0.0,
                Align::Start,
                vec![glyph(step.symbol.icon(*is_night), TextSize::Display, step.symbol.color(*is_night))],
            ),
            column_aligned(1.0, Align::Start, middle_rows).grow(),
            column_aligned(0.5, Align::End, details),
        ];
        line_aligned(3.0, Align::Start, parts)
    }

    fn sun_line(&self, sun: SunTimes) -> Option<Node> {
        // Where the sun stays up or down all day, there are no times to show.
        let SunTimes::RisesAndSets { rise, set } = sun else { return None };
        let (rise, set) = (self.date_time_format.time(rise), self.date_time_format.time(set));
        let values = [("sunrise", rise.as_str().into()), ("sunset", set.as_str().into())];
        let spoken = capitalize(&self.texts.t("sunrise_sunset", &values));
        let parts = [("sunrise", rise), ("sunset", set)].map(|(icon, time)| {
            line(1.0, vec![glyph(icon, TextSize::Body, "textDim"), text(time, TextSize::Small, "textSoft")])
        });
        Some(line(2.0, parts.into()).id("sun").spoken(spoken))
    }

    fn percent_text(&self, number: f64) -> String {
        self.texts.t("percent", &[("n", number.round().into())])
    }

    fn millimetres_text(&self, rain: f64) -> String {
        self.texts.t("millimetres", &[("count", ((rain * 10.0).round() / 10.0).into())])
    }

    /// Returns the next hours. The keyboard stops at them once, and the arrow keys move between them.
    fn hours_section(&self, hours: &[Hour]) -> Node {
        let has_rain = hours.iter().any(|h| h.step.rain > MIN_HOUR_RAIN_MM);
        let has_chance = hours.iter().any(|h| h.step.chance >= MIN_CHANCE_PERCENT);
        let hour_column = |(i, Hour { step, is_night }): (usize, &Hour)| {
            let temperature = self.units.format_temperature(step.temperature);
            let chance_text = if step.chance >= MIN_CHANCE_PERCENT {
                self.percent_text(step.chance)
            } else {
                String::new()
            };
            let rain = if step.rain > MIN_HOUR_RAIN_MM { step.rain } else { 0.0 };
            let spoken = join_filled(
                [
                    self.date_time_format.time(step.at),
                    temperature.clone(),
                    self.weather_text(step.symbol),
                    if rain > 0.0 { self.millimetres_text(rain) } else { String::new() },
                    if chance_text.is_empty() {
                        String::new()
                    } else {
                        format!("{} {chance_text}", self.t("rain"))
                    },
                ],
                ", ",
            );
            let mut parts = vec![
                text(self.date_time_format.hour(step.at, i == 0), TextSize::Tiny, "textDim"),
                glyph(step.symbol.icon(*is_night), TextSize::Title, step.symbol.color(*is_night)),
                text(temperature, TextSize::Small, "text"),
            ];
            if has_rain {
                parts.push(line(0.0, vec![rain_bar(rain)]));
            }
            if has_chance {
                // A space takes the place of the number, so that all rows have the same height.
                let chance_text = if chance_text.is_empty() { " ".into() } else { chance_text };
                parts.push(text(chance_text, TextSize::Tiny, "blue"));
            }
            column_aligned(1.0, Align::Center, parts).id(format!("hour:{i}")).spoken(spoken)
        };
        let children: Vec<_> = hours.iter().enumerate().map(hour_column).collect();
        let columns = u16::try_from(children.len()).unwrap_or(1);
        let grid = Kind::Grid { columns, gap: 0.0, children }.into();
        Kind::Group { current: "hour:0".into(), arrow_action: None, children: vec![grid] }.into()
    }

    /// Returns the days. Each has a bar for its temperatures, on a scale that is the same for the whole week.
    fn days_section(&self, days: &[Day]) -> Node {
        let week_low = days.iter().map(|d| d.low).fold(0.0, f64::min);
        let week_high = days.iter().map(|d| d.high).fold(1.0, f64::max);
        let day_row = |(i, day): (usize, &Day)| {
            let name = match i {
                0 => self.t("today"),
                1 => self.t("tomorrow"),
                _ => capitalize(&self.date_time_format.weekday_and_day(noon_ms(day.date))),
            };
            let [low_text, high_text] = [day.low, day.high].map(|t| self.units.format_temperature(t));
            let rain = if day.rain >= MIN_DAY_RAIN_MM { day.rain } else { 0.0 };
            let range_text = if low_text == high_text {
                high_text.clone()
            } else {
                self.texts.t(
                    "low_to_high",
                    &[("low", low_text.as_str().into()), ("high", high_text.as_str().into())],
                )
            };
            let spoken_parts = [
                self.weather_text(day.symbol),
                range_text,
                if rain > 0.0 { self.millimetres_text(rain) } else { String::new() },
            ];
            // A screen reader gets the weekday as a whole word.
            let spoken_day = if i < 2 {
                name.clone()
            } else {
                capitalize(&self.date_time_format.format_date(day.date, "dddd d"))
            };
            let spoken = format!("{spoken_day}: {}", join_filled(spoken_parts, ", "));
            let rain_text = if rain > 0.0 {
                self.texts.t("mm", &[("n", self.texts.format_number(rain, 1).into())])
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
                column_aligned(0.0, Align::End, vec![text(low_text, TextSize::Small, "textDim")]),
                temperature_bar(day, week_low, week_high).grow(),
                text(high_text, TextSize::Small, "text"),
                column_aligned(0.0, Align::End, vec![text(rain_text, TextSize::Small, "blue")]),
            ];
            line(2.0, parts).id(format!("day:{i}")).spoken(spoken)
        };
        Kind::Table { gap: 2.0, children: days.iter().enumerate().map(day_row).collect() }.into()
    }

    fn view(&self, root: Node) -> View {
        View { root, title: self.t("pill_name"), width: CardWidth::S, style: Style::Card, focus: None }
    }
}

/// Returns the middle of a day in the computer's time zone.
fn noon_ms(date: Date) -> i64 {
    let time = date.at(12, 0, 0, 0).to_zoned_datetime(TimeZone::system());
    time.map_or(0, |time| time.timestamp().as_millisecond())
}

/// Returns which of the eight compass points a direction in degrees is nearest to.
fn compass_point(degrees: f64) -> &'static str {
    const POINTS: [&str; 8] = ["n", "ne", "e", "se", "s", "sw", "w", "nw"];
    POINTS[(degrees.rem_euclid(360.0) / 45.0).round() as usize % 8]
}

/// Draws a bar for how much falls in an hour.
fn rain_bar(rain: f64) -> Node {
    let height = (rain as f32 * 8.0).clamp(2.0, 12.0);
    let shapes =
        if rain > 0.0 { vec![rounded_bar(0.0, 12.0 - height, 8.0, height, "blue")] } else { Vec::new() };
    Node::from(Kind::Drawing { width: 8.0, height: 12.0, shapes, areas: Vec::new() }).spoken("")
}

/// Draws a bar from the day's lowest temperature to its highest, on the week's scale. The colour only repeats
/// what the numbers beside it say.
fn temperature_bar(day: &Day, week_low: f64, week_high: f64) -> Node {
    const WIDTH: f32 = 100.0;
    let position = |t: f64| ((t - week_low) / (week_high - week_low).max(1.0)) as f32 * WIDTH;
    let width = (position(day.high) - position(day.low)).max(4.0);
    let color = if day.high <= 0.0 {
        "blue"
    } else if day.low >= 15.0 {
        "orange"
    } else {
        "aqua"
    };
    let shapes = vec![
        rounded_bar(0.0, 0.0, WIDTH, 4.0, "bgHigh"),
        rounded_bar(position(day.low).min(WIDTH - width), 0.0, width, 4.0, color),
    ];
    Node::from(Kind::Drawing { width: WIDTH, height: 4.0, shapes, areas: Vec::new() }).spoken("")
}

fn rounded_bar(x: f32, y: f32, width: f32, height: f32, color: &str) -> Shape {
    let paint = Paint { fill: Some(Fill::Color(Color::theme(color))), ..Paint::default() };
    Shape::Rect { x, y, width, height, radius: 2.0, paint }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::forecast::ForecastLength;
    use ostrobar_pill::{Settings, load_texts};
    use ostrobar_protocol::{check, message::Surroundings};

    /// 2026-11-25 14:40 UTC.
    const NOW: i64 = 1_795_617_600_000;

    fn views(language: &str, change_data: impl FnOnce(&mut ViewData)) -> [View; 2] {
        let surroundings =
            Surroundings { language: language.into(), locale: "sv_SE".into(), ..Surroundings::default() };
        let texts = load_texts(&surroundings);
        let steps = crate::provider::sample_steps().unwrap_or_default();
        let mut view_data = ViewData {
            texts: &texts,
            date_time_format: DateTimeFormat::new(&surroundings, &Settings::new()),
            units: Units::default(),
            place: BarLocation::Named("Stockholm"),
            provider: WeatherProvider::SMHI,
            model: "",
            forecast: Forecast::new(
                &steps,
                (59.33, 18.07),
                NOW,
                &TimeZone::UTC,
                ForecastLength { hours: 12, days: 7 },
            ),
            problem: None,
            old_since: None,
        };
        change_data(&mut view_data);
        let views = [view_data.tab(), view_data.card()];
        for view in &views {
            assert_eq!(check::check_view(view), check::Report::default());
        }
        views
    }

    /// Collects everything that a screen reader says for a node.
    fn collect_spoken(node: &Node, spoken_texts: &mut Vec<String>) {
        match (&node.spoken, &node.kind) {
            (Some(spoken), _) => spoken_texts.push(spoken.clone()),
            (None, Kind::Text { text, .. }) => spoken_texts.push(text.clone()),
            _ => node.children().iter().for_each(|child| collect_spoken(child, spoken_texts)),
        }
    }

    fn spoken_texts(view: &View) -> Vec<String> {
        let mut texts = Vec::new();
        collect_spoken(&view.root, &mut texts);
        texts
    }

    #[test]
    fn the_card_links_to_the_service() {
        for provider in WeatherProvider::ALL {
            let [_, card] = views("en", |data| data.provider = provider);
            let credit = card.root.find("credit:0").and_then(|node| node.spoken.clone());
            assert_eq!(credit, Some(format!("Weather data from {}", provider.name())));
        }
    }

    #[test]
    fn an_old_forecast_says_so() {
        let says_age = |old_since| {
            views("en", |data| data.old_since = old_since)
                .map(|view| spoken_texts(&view).iter().any(|spoken| spoken.contains("fetched")))
        };
        assert_eq!(says_age(None), [false, false]);
        assert_eq!(says_age(Some(NOW)), [true, true]);
    }

    #[test]
    fn each_part_is_read_as_one_in_whole_words() {
        let [tab, card] = views("sv", |_| {});
        assert!(tab.root.is_read_as_one());
        let spoken = spoken_texts(&card);
        // The place and the button that changes it, now, the sun, three details, twelve hours, seven days
        // and the link to the service.
        assert_eq!(spoken.len(), 2 + 1 + 1 + 3 + 12 + 7 + 1, "{spoken:#?}");
        assert_eq!(spoken[0], "Stockholm, SMHI");
        assert!(spoken.iter().all(|text| !text.contains('.')), "a decimal comma: {spoken:#?}");
        assert!(spoken[4].starts_with("Vind: ") && spoken[4].contains("per sekund"), "{}", spoken[4]);
        assert!(spoken[19].starts_with("Idag: ") && spoken[19].contains(" till "), "{}", spoken[19]);
        assert!(spoken.iter().all(|text| !text.contains(" mm") && !text.contains("m/s")), "{spoken:#?}");
    }

    #[test]
    fn without_a_forecast_it_says_why() {
        let reasons = |change_data: fn(&mut ViewData)| {
            let [tab, card] = views("en", |view_data| {
                view_data.forecast = None;
                change_data(view_data);
            });
            (spoken_texts(&tab).join(" "), spoken_texts(&card).pop().unwrap_or_default())
        };
        let in_both = |text: &str| (text.to_owned(), text.to_owned());
        assert_eq!(reasons(|_| {}), in_both("Loading…"));
        assert_eq!(reasons(|view_data| view_data.place = BarLocation::Loading), in_both("Loading…"));
        assert!(reasons(|view_data| view_data.place = BarLocation::Unknown).1.contains("keyring"));
        assert_eq!(
            reasons(|view_data| view_data.problem = Some(FetchProblem::NoAnswer)),
            in_both("SMHI can't be reached")
        );
        assert!(
            reasons(|view_data| view_data.problem = Some(FetchProblem::OutsideArea))
                .0
                .contains("no forecast for Stockholm")
        );
        let [_, old_card] = views("en", |view_data| view_data.problem = Some(FetchProblem::NoAnswer));
        assert_eq!(spoken_texts(&old_card)[0], "Stockholm, SMHI, offline");
    }

    #[test]
    fn the_wind_has_eight_points() {
        let points = [0.0, 22.0, 23.0, 180.0, 337.0, 338.0, 360.0, -90.0].map(compass_point);
        assert_eq!(points, ["n", "n", "ne", "s", "nw", "n", "n", "w"]);
    }
}
