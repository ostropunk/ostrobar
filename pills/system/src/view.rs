//! What the pill shows: the tab and the card.

use crate::{
    computer::Computer,
    gpu::Gpu,
    processes::{ProcessUse, Processes},
};
use ostrobar_pill::{
    Texts, Units,
    elements::{bold_text, column, column_aligned, glyph, line, text},
};
use ostrobar_protocol::{
    drawing::{Fill, Paint, Shape},
    look::{Align, CardWidth, Color, TextSize},
    node::{Kind, Node},
    view::{Style, View},
};
use std::collections::VecDeque;

/// The CPU, the memory or the GPU counts as busy from here, in percent.
const BUSY_PERCENT: f64 = 90.0;
/// From here the temperature is shown as a warning, in °C.
const WARM_DEGREES: f64 = 75.0;
/// From here the temperature is shown as an error, in °C.
const HOT_DEGREES: f64 = 85.0;
/// From here a process is marked for using a lot of CPU, in percent of one core.
const BUSY_PROCESS_PERCENT: f64 = 50.0;
/// The width of the drawings, in their own units.
const DRAWING_WIDTH: f32 = 368.0;
/// The height of a graph.
const GRAPH_HEIGHT: f32 = 34.0;
/// The height of the bars for the cores.
const CORE_BARS_HEIGHT: f32 = 16.0;

/// The id of what the tab shows.
pub const TAB_ID: &str = "tab";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TabPart {
    Cpu,
    Ram,
    Temperature,
}

impl TabPart {
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "cpu" => Some(Self::Cpu),
            "ram" => Some(Self::Ram),
            "temp" => Some(Self::Temperature),
            _ => None,
        }
    }
}

/// Everything that the views are made from.
pub struct ViewData<'a> {
    pub texts: &'a Texts,
    pub units: Units,
    pub computer: &'a Computer,
    pub processes: &'a Processes,
    pub gpu: Option<&'a Gpu>,
    /// How many readings a graph has room for.
    pub max_readings: usize,
}

impl ViewData<'_> {
    fn t(&self, key: &str) -> String {
        self.texts.t(key, &[])
    }

    fn percent_text(&self, percent: f64, decimals: usize) -> String {
        self.texts.t("percent", &[("n", self.texts.format_number(percent, decimals).into())])
    }

    fn temperature_text(&self, celsius: Option<f64>) -> String {
        celsius.map_or("–".into(), |celsius| self.units.temperature_with_unit(celsius))
    }

    /// Writes a size as "512 MiB" or "15.6 GiB".
    fn size_text(&self, mib: f64) -> String {
        if mib >= 1024.0 {
            return self.gib_text(mib / 1024.0, 1);
        }
        self.texts.t("size_mib", &[("n", self.texts.format_number(mib, 0).into())])
    }

    fn gib_text(&self, gib: f64, decimals: usize) -> String {
        self.texts.t("size_gib", &[("n", self.texts.format_number(gib, decimals).into())])
    }

    fn spoken_share(&self, used: f64, total: f64) -> String {
        let format_gib = |bytes: f64| self.texts.format_number(bytes / GIB, 1);
        self.texts
            .t("of_gigabytes", &[("used", format_gib(used).into()), ("total", format_gib(total).into())])
    }

    /// Returns the colour for the CPU. A high temperature is more important than a high load.
    fn cpu_color(&self) -> &'static str {
        match self.computer.cpu_temperature {
            Some(degrees) if degrees >= WARM_DEGREES => temperature_color(Some(degrees)),
            _ => busy_color(self.computer.cpu_percent),
        }
    }

    /// The answer to the command `system get`.
    pub fn status_text(&self) -> String {
        let memory = &self.computer.memory;
        let temperature =
            self.computer.cpu_temperature.map(|_| self.temperature_text(self.computer.cpu_temperature));
        let mut status = format!(
            "cpu {:.0}% · ram {:.0}% ({:.1} GiB)",
            self.computer.cpu_percent,
            memory.used_percent(),
            memory.used / GIB
        );
        if let Some(temperature) = temperature {
            status += &format!(" · {temperature}");
        }
        status
    }

    pub fn tab(&self, shown_parts: &[TabPart]) -> View {
        let computer = self.computer;
        let tab_part = |part: &TabPart| {
            // The icons aren't read aloud, so a screen reader gets the names in words.
            let (icon, name, value, color) = match part {
                TabPart::Cpu => ("cpu", "CPU ", self.percent_text(computer.cpu_percent, 0), self.cpu_color()),
                TabPart::Ram => {
                    let percent = computer.memory.used_percent();
                    ("memory", "RAM ", self.percent_text(percent, 0), busy_color(percent))
                }
                TabPart::Temperature => {
                    let degrees = computer.cpu_temperature;
                    degrees?;
                    ("temperature", "", self.temperature_text(degrees), temperature_color(degrees))
                }
            };
            let icon = glyph(icon, TextSize::Body, "textDim");
            let spoken = format!("{name}{value}");
            Some((line(1.0, vec![icon, text(value, TextSize::Body, color)]), spoken))
        };
        // If there is too little room on the bar, only the first part is shown.
        let (parts, spoken_parts): (Vec<_>, Vec<_>) = shown_parts.iter().filter_map(tab_part).unzip();
        let parts = parts.into_iter().enumerate();
        let parts = parts.map(|(i, part)| if i == 0 { part } else { part.extra() }).collect();
        self.view(line(1.5, parts).id(TAB_ID).spoken(spoken_parts.join(", ")))
    }

    pub fn card(&self) -> View {
        let computer = self.computer;
        let mut cpu_nodes = vec![self.cpu_line(), graph(&computer.cpu_history, self.max_readings, "accent")];
        if !computer.core_percents.is_empty() {
            cpu_nodes.push(core_bars(&computer.core_percents));
        }
        let mut blocks = vec![column(1.5, cpu_nodes)];
        let memory_graph = graph(&computer.memory_history, self.max_readings, "highlight");
        blocks.push(column(1.5, vec![self.memory_line(), memory_graph]));
        let other_nodes: Vec<_> =
            self.gpu.map(|gpu| self.gpu_line(gpu)).into_iter().chain(self.disks_line()).collect();
        if !other_nodes.is_empty() {
            blocks.push(column(1.5, other_nodes));
        }
        blocks.push(self.process_list());
        blocks.extend(self.processes.bar_use.as_ref().map(|bar| self.bar_line(bar)));
        self.view(column(3.0, blocks))
    }

    fn cpu_line(&self) -> Node {
        let (percent, temperature) = (self.computer.cpu_percent, self.computer.cpu_temperature);
        let mut spoken = format!("CPU {}", self.percent_text(percent, 0));
        if temperature.is_some() {
            spoken += &format!(", {}", self.temperature_text(temperature));
        }
        let title = format!("CPU  {}", self.percent_text(percent, 0));
        let color =
            if temperature.is_some() { temperature_color_or(temperature, "textSoft") } else { "textFaint" };
        heading(("cpu", title, self.cpu_color()), self.temperature_nodes(temperature, color), spoken)
            .id("cpu")
    }

    fn temperature_nodes(&self, degrees: Option<f64>, color: &str) -> Vec<Node> {
        vec![
            glyph("temperature", TextSize::Small, color),
            text(self.temperature_text(degrees), TextSize::Small, color),
        ]
    }

    fn memory_line(&self) -> Node {
        let memory = &self.computer.memory;
        let percent = memory.used_percent();
        let used_text = self.spoken_share(memory.used, memory.total);
        let mut spoken = format!("RAM {}, {used_text}", self.percent_text(percent, 0));
        let mut sizes = format!(
            "{} / {}",
            self.texts.format_number(memory.used / GIB, 1),
            self.gib_text(memory.total / GIB, 1)
        );
        if memory.swap_total > 0.0 {
            spoken += &format!(", swap {}", self.spoken_share(memory.swap_used, memory.swap_total));
            sizes += &format!("  ·  swap {}", self.gib_text(memory.swap_used / GIB, 1));
        }
        let title = format!("RAM  {}", self.percent_text(percent, 0));
        heading(
            ("memory", title, busy_color(percent)),
            vec![text(sizes, TextSize::Small, "textSoft")],
            spoken,
        )
        .id("ram")
    }

    fn gpu_line(&self, gpu: &Gpu) -> Node {
        let load_text = gpu.load.map(|load| self.percent_text(load, 0));
        let temperature = gpu.temperature.map(|_| self.temperature_text(gpu.temperature));
        let spoken_parts: Vec<_> =
            [Some(gpu.name.clone()), load_text, temperature].into_iter().flatten().collect();
        let color = temperature_color_or(gpu.temperature, "textSoft");
        let mut details = if gpu.temperature.is_some() {
            self.temperature_nodes(gpu.temperature, color)
        } else {
            Vec::new()
        };
        if let Some((used, total)) = gpu.memory {
            let separator = if details.is_empty() { "" } else { " ·  " };
            let used_text = self.texts.format_number(used / 1024.0, 1);
            details.push(text(
                format!("{separator}{used_text} / {}", self.gib_text(total / 1024.0, 0)),
                TextSize::Small,
                color,
            ));
        }
        let load_text = gpu.load.map_or("–".into(), |load| self.percent_text(load, 0));
        let title = format!("{}  {load_text}", gpu.name);
        heading(("gpu", title, busy_color(gpu.load.unwrap_or_default())), details, spoken_parts.join(", "))
            .id("gpu")
    }

    fn disks_line(&self) -> Option<Node> {
        let disks = self.computer.disk_temperatures.iter().enumerate();
        let disks: Vec<_> =
            disks.map(|(i, degrees)| format!("NVMe {} {}", i + 1, self.temperature_text(*degrees))).collect();
        let line = text(disks.join("   ·   "), TextSize::Small, "textSoft").spoken(disks.join(", "));
        (!disks.is_empty()).then(|| line.id("disks"))
    }

    fn process_list(&self) -> Node {
        let heading = Kind::Heading { text: self.t("processes") }.into();
        let Some(top_processes) = &self.processes.busiest else {
            return column(
                1.0,
                vec![heading, text(self.t("reading"), TextSize::Small, "textFaint").id("reading")],
            );
        };
        let process_row = |(i, process): (usize, &ProcessUse)| {
            let color = if process.cpu >= BUSY_PROCESS_PERCENT { "warning" } else { "textSoft" };
            let parts = vec![
                text(&process.name, TextSize::Small, "text").grow(),
                text(self.percent_text(process.cpu, 1), TextSize::Small, color),
                column_aligned(
                    0.0,
                    Align::End,
                    vec![text(self.size_text(process.memory), TextSize::Small, "textSoft")],
                ),
            ];
            let cpu = self.percent_text(process.cpu, 1);
            let spoken_details = format!("CPU {cpu}, {}", spoken_size(self.texts, process.memory));
            line(3.0, parts).id(format!("process:{i}")).spoken(&*process.name).spoken_details(spoken_details)
        };
        let table =
            Kind::Table { gap: 0.5, children: top_processes.iter().enumerate().map(process_row).collect() };
        column(1.0, vec![heading, table.into()])
    }

    /// Builds the line about the bar and its pills.
    fn bar_line(&self, bar_use: &ProcessUse) -> Node {
        let bar_text = |memory: String, cpu: String| {
            self.texts.t("this_bar_ram_cpu", &[("value", memory.into()), ("bar_cpu", cpu.into())])
        };
        let spoken = bar_text(spoken_size(self.texts, bar_use.memory), self.percent_text(bar_use.cpu, 1));
        let shown_text = bar_text(self.size_text(bar_use.memory), self.percent_text(bar_use.cpu, 1));
        text(shown_text, TextSize::Small, "textFaint").spoken(spoken.replace(" · ", ", ")).id("bar")
    }

    fn view(&self, root: Node) -> View {
        View { root, title: self.t("system"), width: CardWidth::S, style: Style::Card, focus: None }
    }
}

const GIB: f64 = (1u64 << 30) as f64;

fn busy_color(percent: f64) -> &'static str {
    if percent >= BUSY_PERCENT { "warning" } else { "text" }
}

fn temperature_color(degrees: Option<f64>) -> &'static str {
    temperature_color_or(degrees, "text")
}

fn temperature_color_or(degrees: Option<f64>, normal_color: &'static str) -> &'static str {
    match degrees {
        Some(degrees) if degrees >= HOT_DEGREES => "error",
        Some(degrees) if degrees >= WARM_DEGREES => "warning",
        _ => normal_color,
    }
}

/// Builds a heading: what it is and how busy it is, with more details at the end. A screen reader reads it
/// all as one text, `spoken`.
fn heading((icon, title, color): (&str, String, &str), details: Vec<Node>, spoken: String) -> Node {
    let mut parts =
        vec![glyph(icon, TextSize::Medium, color), bold_text(title, TextSize::Medium, color).grow()];
    parts.extend(details);
    line(1.5, parts).spoken(spoken)
}

/// Draws a graph from 0 to 100 %, with the newest reading to the right. It has a background, so that it looks
/// like a graph even when the line is flat.
fn graph(values: &VecDeque<f64>, max_readings: usize, color: &str) -> Node {
    let background = rect((0.0, 0.0, DRAWING_WIDTH, GRAPH_HEIGHT), 0.0, "bgRaised");
    let spacing = DRAWING_WIDTH / max_readings.saturating_sub(1).max(1) as f32;
    let first_x = DRAWING_WIDTH - values.len().saturating_sub(1) as f32 * spacing;
    let point_text = |(i, percent): (usize, &f64)| {
        let y = GRAPH_HEIGHT - 1.0 - *percent as f32 / 100.0 * (GRAPH_HEIGHT - 2.0);
        format!("{:.1} {y:.1}", first_x + i as f32 * spacing)
    };
    let points: Vec<_> = values.iter().enumerate().map(point_text).collect();
    let mut shapes = vec![background];
    if points.len() > 1 {
        let line_path = points.join(" L");
        let area_path =
            format!("M{first_x:.1} {GRAPH_HEIGHT} L{line_path} L{DRAWING_WIDTH} {GRAPH_HEIGHT} Z");
        let color = Color::theme(color);
        let fill = Paint { fill: Some(Fill::Color(color.clone())), opacity: Some(0.18), ..Paint::default() };
        let stroke = Paint { stroke: Some(color), stroke_width: Some(1.5), ..Paint::default() };
        shapes.push(Shape::Path { d: area_path, paint: fill });
        shapes.push(Shape::Path { d: format!("M{line_path}"), paint: stroke });
    }
    drawing(GRAPH_HEIGHT, shapes)
}

/// Draws a bar for each core.
fn core_bars(percents: &[f64]) -> Node {
    let spacing = (DRAWING_WIDTH + 2.0) / percents.len() as f32;
    // If there are many cores, the space between the bars gets smaller.
    let bar_width = (spacing - 2.0).max(spacing / 2.0);
    let core_bar = |(i, percent): (usize, &f64)| {
        let (x, bar_height) = (i as f32 * spacing, (*percent as f32 / 100.0 * CORE_BARS_HEIGHT).max(1.0));
        let color = if *percent >= BUSY_PERCENT { "warning" } else { "accent" };
        [
            rect((x, 0.0, bar_width, CORE_BARS_HEIGHT), 2.0, "bgHigh"),
            rect((x, CORE_BARS_HEIGHT - bar_height, bar_width, bar_height), 2.0, color),
        ]
    };
    drawing(CORE_BARS_HEIGHT, percents.iter().enumerate().flat_map(core_bar).collect())
}

fn rect((x, y, width, height): (f32, f32, f32, f32), radius: f32, color: &str) -> Shape {
    let paint = Paint { fill: Some(Fill::Color(Color::theme(color))), ..Paint::default() };
    Shape::Rect { x, y, width, height, radius: radius.min(height / 2.0).min(width / 2.0), paint }
}

fn drawing(height: f32, shapes: Vec<Shape>) -> Node {
    Node::from(Kind::Drawing { width: DRAWING_WIDTH, height, shapes, areas: Vec::new() }).spoken("")
}

/// Returns a size in words, such as "1.5 gigabytes".
fn spoken_size(texts: &Texts, mib: f64) -> String {
    if mib >= 1024.0 {
        let gib = (mib / 1024.0 * 10.0).round() / 10.0;
        return texts.t("gigabytes", &[("count", gib.into())]);
    }
    texts.t("megabytes", &[("count", mib.round().into())])
}

#[cfg(test)]
mod tests {
    use super::*;
    use ostrobar_protocol::message::Surroundings;

    #[test]
    fn one_megabyte_and_several() {
        let sizes = |language: &str, locale: &str| {
            let surroundings =
                Surroundings { language: language.into(), locale: locale.into(), ..Default::default() };
            let texts = ostrobar_pill::load_texts(&surroundings);
            [1.2, 512.0, 1024.0, 1536.0].map(|mib| spoken_size(&texts, mib))
        };
        assert_eq!(sizes("en", "en_GB"), ["1 megabyte", "512 megabytes", "1 gigabyte", "1.5 gigabytes"]);
        assert_eq!(sizes("pl", "pl_PL"), ["1 megabajt", "512 megabajtów", "1 gigabajt", "1,5 gigabajta"]);
    }
}
