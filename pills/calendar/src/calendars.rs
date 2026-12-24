//! The calendars. Each one is a folder that vdirsyncer syncs with a server and khal reads.

use crate::agenda::normalize_color;
use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
};

/// The theme's colours that calendars can have.
const ACCENT_COLORS: [&str; 7] = ["red", "orange", "yellow", "green", "aqua", "blue", "purple"];
/// The colour of a calendar that has none of its own.
const DEFAULT_COLOR: &str = "green";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Calendar {
    pub folder: PathBuf,
    pub name: String,
    pub color: String,
    /// The calendar can't be changed. That goes for Google's own calendars, such as holidays and birthdays.
    pub read_only: bool,
}

/// Returns the calendars, sorted by the names of their folders. Calendars without any events now are
/// included, so that each one keeps its colour.
pub fn read_calendars(root: &Path) -> Vec<Calendar> {
    let entries = fs::read_dir(root).into_iter().flatten().flatten().map(|entry| entry.path());
    let mut folders: Vec<_> = entries.filter(|path| path.is_dir()).collect();
    folders.sort();
    folders.into_iter().map(Calendar::new).collect()
}

impl Calendar {
    fn new(folder: PathBuf) -> Self {
        let read_file =
            |file: &str| fs::read_to_string(folder.join(file)).unwrap_or_default().trim().to_owned();
        let id = folder.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let name =
            Some(read_file("displayname")).filter(|name| !name.is_empty()).unwrap_or_else(|| id.clone());
        Self { name, color: normalize_color(&read_file("color")), read_only: id.contains("@virtual"), folder }
    }
}

/// Which of the theme's colours each calendar gets. They all get different ones as long as there are enough,
/// and each is as close as possible to the calendar's own colour.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CalendarColors(HashMap<String, &'static str>);

impl CalendarColors {
    /// Chooses the colours. `theme_hue` returns the hue of one of the theme's colours, by its name.
    pub fn new(calendars: &[Calendar], theme_hue: impl Fn(&str) -> Option<f32>) -> Self {
        let accent_hues = ACCENT_COLORS.map(|name| theme_hue(name).unwrap_or_default());
        let mut own_colors: Vec<_> = calendars
            .iter()
            .map(|calendar| calendar.color.clone())
            .filter(|color| !color.is_empty())
            .collect();
        own_colors.sort();
        own_colors.dedup();
        let costs: Vec<_> = own_colors
            .iter()
            .map(|color| accent_hues.map(|accent_hue| hue_distance(hue(color), accent_hue)))
            .collect();
        let chosen = if own_colors.len() > ACCENT_COLORS.len() {
            costs.iter().map(lowest_cost_index).collect()
        } else {
            choose_different_accents(&costs)
        };
        Self(own_colors.into_iter().zip(chosen.into_iter().map(|i| ACCENT_COLORS[i])).collect())
    }

    pub fn accent_color(&self, color: &str) -> &'static str {
        self.0.get(color).copied().unwrap_or(DEFAULT_COLOR)
    }
}

type Costs = [f32; ACCENT_COLORS.len()];

fn lowest_cost_index(costs: &Costs) -> usize {
    (0..costs.len()).min_by(|a, b| costs[*a].total_cmp(&costs[*b])).unwrap_or_default()
}

/// Finds the choice where the colours change the least in total, with a different one for each calendar. With
/// seven calendars, there are 5040 ways to try.
fn choose_different_accents(costs: &[Costs]) -> Vec<usize> {
    fn try_accents(
        costs: &[Costs],
        taken_accents: &mut Vec<usize>,
        total_cost: f32,
        best: &mut (f32, Vec<usize>),
    ) {
        if total_cost >= best.0 {
            return;
        }
        let Some(next_costs) = costs.get(taken_accents.len()) else {
            *best = (total_cost, taken_accents.clone());
            return;
        };
        for (i, cost) in next_costs.iter().enumerate() {
            if !taken_accents.contains(&i) {
                taken_accents.push(i);
                try_accents(costs, taken_accents, total_cost + cost, best);
                taken_accents.pop();
            }
        }
    }
    let mut best = (f32::INFINITY, Vec::new());
    try_accents(costs, &mut Vec::new(), 0.0, &mut best);
    best.1
}

/// Returns how far apart two hues are. They are on a circle, so 0.95 and 0.05 are close.
fn hue_distance(a: f32, b: f32) -> f32 {
    let distance = (a - b).abs();
    distance.min(1.0 - distance)
}

/// Returns the hue of a colour, from 0 to 1. A grey has no hue, and gives 0.
pub fn hue(color: &str) -> f32 {
    let read_part = |start: usize| {
        color.get(start..start + 2).and_then(|digits| u8::from_str_radix(digits, 16).ok()).unwrap_or(0)
    };
    let [r, g, b] = [1, 3, 5].map(|start| f32::from(read_part(start)));
    let (largest, smallest) = (r.max(g).max(b), r.min(g).min(b));
    let span = largest - smallest;
    let sector = match largest {
        _ if span == 0.0 => 0.0,
        _ if largest == r => (g - b) / span,
        _ if largest == g => 2.0 + (b - r) / span,
        _ => 4.0 + (r - g) / span,
    };
    (sector / 6.0).rem_euclid(1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn theme_hue(name: &str) -> Option<f32> {
        let color = match name {
            "red" => "#e67e80",
            "orange" => "#e69875",
            "yellow" => "#dbbc7f",
            "green" => "#a7c080",
            "aqua" => "#83c092",
            "blue" => "#7fbbb3",
            _ => "#d699b6",
        };
        Some(hue(color))
    }

    fn calendar(color: &str) -> Calendar {
        Calendar { folder: PathBuf::new(), name: String::new(), color: color.into(), read_only: false }
    }

    #[test]
    fn each_calendar_has_its_own_colour() {
        let two_blues = ["#4986e7", "#4985e6", "#f83a22"].map(calendar);
        let colors = CalendarColors::new(&two_blues, theme_hue);
        assert_ne!(colors.accent_color("#4986e7"), colors.accent_color("#4985e6"));
        assert_eq!((colors.accent_color("#f83a22"), colors.accent_color("#ffffff")), ("red", "green"));
        let many_calendars: Vec<_> = (0..9).map(|i| calendar(&format!("#f83a2{i}"))).collect();
        assert_eq!(CalendarColors::new(&many_calendars, theme_hue).accent_color("#f83a28"), "red");
    }

    #[test]
    fn a_hue_is_round_the_circle() {
        assert_eq!(["#ff0000", "#00ff00", "#0000ff", "#777777"].map(hue), [0.0, 2.0 / 6.0, 4.0 / 6.0, 0.0]);
        assert!((hue_distance(0.95, 0.05) - 0.1).abs() < 1e-6);
    }

    #[test]
    fn a_calendar_is_a_folder() {
        let root = std::env::temp_dir().join(format!("ostrobar-calendars-{}", std::process::id()));
        for (id, name) in [("b", "Mine\n"), ("a@virtual", "Holidays"), ("c", "")] {
            fs::create_dir_all(root.join(id)).unwrap();
            if !name.is_empty() {
                fs::write(root.join(id).join("displayname"), name).unwrap();
            }
        }
        fs::write(root.join("b/color"), "#4986E7FF\n").unwrap();
        let calendars: Vec<_> = read_calendars(&root)
            .into_iter()
            .map(|calendar| (calendar.name, calendar.color, calendar.read_only))
            .collect();
        fs::remove_dir_all(&root).unwrap();
        let expected = |name: &str, color: &str, read_only| (name.to_owned(), color.to_owned(), read_only);
        assert_eq!(
            calendars,
            [expected("Holidays", "", true), expected("Mine", "#4986e7", false), expected("c", "", false)]
        );
        assert!(read_calendars(&root).is_empty());
    }
}
