//! What the pill shows: the tab and the card.

use crate::{
    computer::Computer,
    gpu::Gpu,
    processes::{Processes, Used},
};
use ostrobar_pill::{
    Texts, Units,
    parts::{bold_text, column, column_aligned, glyph, line, text},
};
use ostrobar_protocol::{
    drawing::{Fill, Paint, Shape},
    look::{Align, CardWidth, Color, TextSize},
    node::{Kind, Node},
    view::{Style, View},
};
use std::collections::VecDeque;

/// The CPU, the memory or the GPU counts as busy from here, in percent.
const BUSY: f64 = 90.0;
/// From here the temperature is shown as a warning, in °C.
const WARM: f64 = 75.0;
/// From here the temperature is shown as an error, in °C.
const HOT: f64 = 85.0;
/// From here a process is marked for using a lot of CPU, in percent of one core.
const MUCH: f64 = 50.0;
/// The width of the drawings, in their own units.
const WIDE: f32 = 368.0;
/// The height of a graph.
const GRAPH: f32 = 34.0;
/// The height of the bars for the cores.
const CORES: f32 = 16.0;

/// The id of what the tab shows.
pub const TAB: &str = "tab";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    Cpu,
    Ram,
    Temperature,
}

impl Part {
    pub fn named(name: &str) -> Option<Self> {
        match name {
            "cpu" => Some(Self::Cpu),
            "ram" => Some(Self::Ram),
            "temp" => Some(Self::Temperature),
            _ => None,
        }
    }
}

/// Everything that the views are made from.
pub struct Load<'a> {
    pub words: &'a Texts,
    pub units: Units,
    pub computer: &'a Computer,
    pub processes: &'a Processes,
    pub gpu: Option<&'a Gpu>,
    /// How many readings a graph has room for.
    pub keeps: usize,
}

impl Load<'_> {
    fn t(&self, key: &str) -> String {
        self.words.t(key, &[])
    }

    fn percent(&self, percent: f64, decimals: usize) -> String {
        self.words.t("percent", &[("n", self.words.number(percent, decimals).into())])
    }

    fn degrees(&self, celsius: Option<f64>) -> String {
        celsius.map_or("–".into(), |celsius| self.units.temperature_with_unit(celsius))
    }

    /// Writes a size as "512 MiB" or "15.6 GiB".
    fn size(&self, mib: f64) -> String {
        if mib >= 1024.0 {
            return self.gib(mib / 1024.0, 1);
        }
        self.words.t("size_mib", &[("n", self.words.number(mib, 0).into())])
    }

    fn size_in_words(&self, mib: f64) -> String {
        if mib >= 1024.0 {
            return self.words.t("gigabytes", &[("mem", self.words.number(mib / 1024.0, 1).into())]);
        }
        self.words.t("megabytes", &[("value", self.words.number(mib, 0).into())])
    }

    fn gib(&self, gib: f64, decimals: usize) -> String {
        self.words.t("size_gib", &[("n", self.words.number(gib, decimals).into())])
    }

    fn of_gigabytes(&self, used: f64, total: f64) -> String {
        let gib = |bytes: f64| self.words.number(bytes / GIB, 1);
        self.words.t("of_gigabytes", &[("gib", gib(used).into()), ("gib2", gib(total).into())])
    }

    /// Returns the colour for the CPU. A high temperature is more important than a high load.
    fn cpu_color(&self) -> &'static str {
        match self.computer.cpu_temperature {
            Some(degrees) if degrees >= WARM => heat(Some(degrees)),
            _ => busy(self.computer.cpu),
        }
    }

    /// The answer to the command `system get`.
    pub fn said(&self) -> String {
        let memory = &self.computer.memory;
        let temperature = self.computer.cpu_temperature.map(|_| self.degrees(self.computer.cpu_temperature));
        let mut said = format!(
            "cpu {:.0}% · ram {:.0}% ({:.1} GiB)",
            self.computer.cpu,
            memory.percent(),
            memory.used / GIB
        );
        if let Some(temperature) = temperature {
            said += &format!(" · {temperature}");
        }
        said
    }

    pub fn tab(&self, show: &[Part]) -> View {
        let computer = self.computer;
        let part = |part: &Part| {
            // The icons aren't read aloud, so a screen reader gets the names in words.
            let (icon, name, value, color) = match part {
                Part::Cpu => ("cpu", "CPU ", self.percent(computer.cpu, 0), self.cpu_color()),
                Part::Ram => {
                    let percent = computer.memory.percent();
                    ("memory", "RAM ", self.percent(percent, 0), busy(percent))
                }
                Part::Temperature => {
                    let degrees = computer.cpu_temperature;
                    degrees?;
                    ("temperature", "", self.degrees(degrees), heat(degrees))
                }
            };
            let icon = glyph(icon, TextSize::Body, "textDim");
            let said = format!("{name}{value}");
            Some((line(1.0, vec![icon, text(value, TextSize::Body, color)]), said))
        };
        // If there is too little room on the bar, only the first part is shown.
        let (parts, said): (Vec<_>, Vec<_>) = show.iter().filter_map(part).unzip();
        let parts = parts.into_iter().enumerate();
        let parts = parts.map(|(i, part)| if i == 0 { part } else { part.extra() }).collect();
        self.view(line(1.5, parts).id(TAB).spoken(said.join(", ")))
    }

    pub fn card(&self) -> View {
        let computer = self.computer;
        let mut all = vec![self.cpu(), graph(&computer.cpu_before, self.keeps, "accent")];
        if !computer.cores.is_empty() {
            all.push(cores(&computer.cores));
        }
        let mut blocks = vec![column(1.5, all)];
        let memory = graph(&computer.memory_before, self.keeps, "highlight");
        blocks.push(column(1.5, vec![self.memory(), memory]));
        let more: Vec<_> = self.gpu.map(|gpu| self.gpu(gpu)).into_iter().chain(self.disks()).collect();
        if !more.is_empty() {
            blocks.push(column(1.5, more));
        }
        blocks.push(self.processes());
        blocks.extend(self.processes.bar.as_ref().map(|bar| self.bar(bar)));
        self.view(column(3.0, blocks))
    }

    fn cpu(&self) -> Node {
        let (percent, temperature) = (self.computer.cpu, self.computer.cpu_temperature);
        let mut said = format!("CPU {}", self.percent(percent, 0));
        if temperature.is_some() {
            said += &format!(", {}", self.degrees(temperature));
        }
        let title = format!("CPU  {}", self.percent(percent, 0));
        let color = if temperature.is_some() { heat_or(temperature, "textSoft") } else { "textFaint" };
        head(("cpu", title, self.cpu_color()), self.heat_part(temperature, color), said).id("cpu")
    }

    fn heat_part(&self, degrees: Option<f64>, color: &str) -> Vec<Node> {
        vec![
            glyph("temperature", TextSize::Small, color),
            text(self.degrees(degrees), TextSize::Small, color),
        ]
    }

    fn memory(&self) -> Node {
        let memory = &self.computer.memory;
        let percent = memory.percent();
        let used = self.of_gigabytes(memory.used, memory.total);
        let mut said = format!("RAM {}, {used}", self.percent(percent, 0));
        let mut sizes =
            format!("{} / {}", self.words.number(memory.used / GIB, 1), self.gib(memory.total / GIB, 1));
        if memory.swap_total > 0.0 {
            said += &format!(", swap {}", self.of_gigabytes(memory.swap_used, memory.swap_total));
            sizes += &format!("  ·  swap {}", self.gib(memory.swap_used / GIB, 1));
        }
        let title = format!("RAM  {}", self.percent(percent, 0));
        head(("memory", title, busy(percent)), vec![text(sizes, TextSize::Small, "textSoft")], said).id("ram")
    }

    fn gpu(&self, gpu: &Gpu) -> Node {
        let load = gpu.load.map(|load| self.percent(load, 0));
        let degrees = gpu.temperature.map(|_| self.degrees(gpu.temperature));
        let said: Vec<_> = [Some(gpu.name.clone()), load, degrees].into_iter().flatten().collect();
        let color = heat_or(gpu.temperature, "textSoft");
        let mut more =
            if gpu.temperature.is_some() { self.heat_part(gpu.temperature, color) } else { Vec::new() };
        if let Some((used, total)) = gpu.memory {
            let before = if more.is_empty() { "" } else { " ·  " };
            let used = self.words.number(used / 1024.0, 1);
            more.push(text(
                format!("{before}{used} / {}", self.gib(total / 1024.0, 0)),
                TextSize::Small,
                color,
            ));
        }
        let load = gpu.load.map_or("–".into(), |load| self.percent(load, 0));
        let title = format!("{}  {load}", gpu.name);
        head(("gpu", title, busy(gpu.load.unwrap_or_default())), more, said.join(", ")).id("gpu")
    }

    fn disks(&self) -> Option<Node> {
        let disks = self.computer.disks.iter().enumerate();
        let disks: Vec<_> = disks.map(|(i, it)| format!("NVMe {} {}", i + 1, self.degrees(*it))).collect();
        let line = text(disks.join("   ·   "), TextSize::Small, "textSoft").spoken(disks.join(", "));
        (!disks.is_empty()).then(|| line.id("disks"))
    }

    fn processes(&self) -> Node {
        let heading = Kind::Heading { text: self.t("processes") }.into();
        let Some(top) = &self.processes.top else {
            return column(
                1.0,
                vec![heading, text(self.t("reading"), TextSize::Small, "textFaint").id("reading")],
            );
        };
        let one = |(i, used): (usize, &Used)| {
            let color = if used.cpu >= MUCH { "warning" } else { "textSoft" };
            let parts = vec![
                text(&used.name, TextSize::Small, "text").grow(),
                text(self.percent(used.cpu, 1), TextSize::Small, color),
                column_aligned(
                    0.0,
                    Align::End,
                    vec![text(self.size(used.memory), TextSize::Small, "textSoft")],
                ),
            ];
            let cpu = self.percent(used.cpu, 1);
            let load = format!("CPU {cpu}, {}", self.size_in_words(used.memory));
            line(3.0, parts).id(format!("process:{i}")).spoken(&*used.name).details(load)
        };
        let rows = Kind::Table { gap: 0.5, children: top.iter().enumerate().map(one).collect() };
        column(1.0, vec![heading, rows.into()])
    }

    /// Builds the line about the bar and its pills.
    fn bar(&self, bar: &Used) -> Node {
        let said = |memory: String, cpu: String| {
            self.words.t("this_bar_ram_cpu", &[("value", memory.into()), ("bar_cpu", cpu.into())])
        };
        let words = said(self.size_in_words(bar.memory), self.percent(bar.cpu, 1));
        let shown = said(self.size(bar.memory), self.percent(bar.cpu, 1));
        text(shown, TextSize::Small, "textFaint").spoken(words.replace(" · ", ", ")).id("bar")
    }

    fn view(&self, root: Node) -> View {
        View { root, name: self.t("system"), width: CardWidth::S, style: Style::Card, focus: None }
    }
}

const GIB: f64 = (1u64 << 30) as f64;

fn busy(percent: f64) -> &'static str {
    if percent >= BUSY { "warning" } else { "text" }
}

fn heat(degrees: Option<f64>) -> &'static str {
    heat_or(degrees, "text")
}

fn heat_or(degrees: Option<f64>, cool: &'static str) -> &'static str {
    match degrees {
        Some(degrees) if degrees >= HOT => "error",
        Some(degrees) if degrees >= WARM => "warning",
        _ => cool,
    }
}

/// Builds a heading: what it is and how busy it is, with more details at the end. A screen reader reads it
/// all as one text, `said`.
fn head((icon, title, color): (&str, String, &str), more: Vec<Node>, said: String) -> Node {
    let mut parts =
        vec![glyph(icon, TextSize::Medium, color), bold_text(title, TextSize::Medium, color).grow()];
    parts.extend(more);
    line(1.5, parts).spoken(said)
}

/// Draws a graph from 0 to 100 %, with the newest reading to the right. It has a background, so that it looks
/// like a graph even when the line is flat.
fn graph(values: &VecDeque<f64>, keeps: usize, color: &str) -> Node {
    let ground = rect((0.0, 0.0, WIDE, GRAPH), 0.0, "bgRaised");
    let step = WIDE / keeps.saturating_sub(1).max(1) as f32;
    let first = WIDE - values.len().saturating_sub(1) as f32 * step;
    let point = |(i, percent): (usize, &f64)| {
        let y = GRAPH - 1.0 - *percent as f32 / 100.0 * (GRAPH - 2.0);
        format!("{:.1} {y:.1}", first + i as f32 * step)
    };
    let points: Vec<_> = values.iter().enumerate().map(point).collect();
    let mut shapes = vec![ground];
    if points.len() > 1 {
        let along = points.join(" L");
        let under = format!("M{first:.1} {GRAPH} L{along} L{WIDE} {GRAPH} Z");
        let color = Color::theme(color);
        let fill = Paint { fill: Some(Fill::Color(color.clone())), opacity: Some(0.18), ..Paint::default() };
        let stroke = Paint { stroke: Some(color), stroke_width: Some(1.5), ..Paint::default() };
        shapes.push(Shape::Path { d: under, paint: fill });
        shapes.push(Shape::Path { d: format!("M{along}"), paint: stroke });
    }
    drawing(GRAPH, shapes)
}

/// Draws a bar for each core.
fn cores(all: &[f64]) -> Node {
    let step = (WIDE + 2.0) / all.len() as f32;
    // If there are many cores, the space between the bars gets smaller.
    let wide = (step - 2.0).max(step / 2.0);
    let bar = |(i, percent): (usize, &f64)| {
        let (x, high) = (i as f32 * step, (*percent as f32 / 100.0 * CORES).max(1.0));
        let color = if *percent >= BUSY { "warning" } else { "accent" };
        [rect((x, 0.0, wide, CORES), 2.0, "bgHigh"), rect((x, CORES - high, wide, high), 2.0, color)]
    };
    drawing(CORES, all.iter().enumerate().flat_map(bar).collect())
}

fn rect((x, y, width, height): (f32, f32, f32, f32), radius: f32, color: &str) -> Shape {
    let paint = Paint { fill: Some(Fill::Color(Color::theme(color))), ..Paint::default() };
    Shape::Rect { x, y, width, height, radius: radius.min(height / 2.0).min(width / 2.0), paint }
}

fn drawing(height: f32, shapes: Vec<Shape>) -> Node {
    Node::from(Kind::Drawing { width: WIDE, height, shapes, areas: Vec::new() }).spoken("")
}
