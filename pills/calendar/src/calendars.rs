//! The calendars. Each one is a folder that vdirsyncer syncs with a server and khal reads.

use crate::agenda::rgb;
use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
};

/// The theme's colours that calendars can have.
const ACCENTS: [&str; 7] = ["red", "orange", "yellow", "green", "aqua", "blue", "purple"];
/// The colour of a calendar that has none of its own.
const PLAIN: &str = "green";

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
pub fn all(root: &Path) -> Vec<Calendar> {
    let entries = fs::read_dir(root).into_iter().flatten().flatten().map(|entry| entry.path());
    let mut folders: Vec<_> = entries.filter(|path| path.is_dir()).collect();
    folders.sort();
    folders.into_iter().map(Calendar::new).collect()
}

impl Calendar {
    fn new(folder: PathBuf) -> Self {
        let says = |file: &str| fs::read_to_string(folder.join(file)).unwrap_or_default().trim().to_owned();
        let id = folder.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let name = Some(says("displayname")).filter(|name| !name.is_empty()).unwrap_or_else(|| id.clone());
        Self { name, color: rgb(&says("color")), read_only: id.contains("@virtual"), folder }
    }
}

/// Which of the theme's colours each calendar gets. They all get different ones as long as there are enough,
/// and each is as close as possible to the calendar's own colour.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Colors(HashMap<String, &'static str>);

impl Colors {
    /// Chooses the colours. `theme` returns the hue of one of the theme's colours, by its name.
    pub fn new(calendars: &[Calendar], theme: impl Fn(&str) -> Option<f32>) -> Self {
        let accents = ACCENTS.map(|name| theme(name).unwrap_or_default());
        let mut own: Vec<_> =
            calendars.iter().map(|one| one.color.clone()).filter(|c| !c.is_empty()).collect();
        own.sort();
        own.dedup();
        let costs: Vec<_> = own.iter().map(|color| accents.map(|accent| apart(hue(color), accent))).collect();
        let chosen =
            if own.len() > ACCENTS.len() { costs.iter().map(nearest).collect() } else { one_each(&costs) };
        Self(own.into_iter().zip(chosen.into_iter().map(|i| ACCENTS[i])).collect())
    }

    pub fn of(&self, color: &str) -> &'static str {
        self.0.get(color).copied().unwrap_or(PLAIN)
    }
}

type Costs = [f32; ACCENTS.len()];

fn nearest(costs: &Costs) -> usize {
    (0..costs.len()).min_by(|a, b| costs[*a].total_cmp(&costs[*b])).unwrap_or_default()
}

/// Finds the choice where the colours change the least in total, with a different one for each calendar. With
/// seven calendars, there are 5040 ways to try.
fn one_each(costs: &[Costs]) -> Vec<usize> {
    fn go(costs: &[Costs], taken: &mut Vec<usize>, sum: f32, best: &mut (f32, Vec<usize>)) {
        if sum >= best.0 {
            return;
        }
        let Some(next) = costs.get(taken.len()) else {
            *best = (sum, taken.clone());
            return;
        };
        for (i, cost) in next.iter().enumerate() {
            if !taken.contains(&i) {
                taken.push(i);
                go(costs, taken, sum + cost, best);
                taken.pop();
            }
        }
    }
    let mut best = (f32::INFINITY, Vec::new());
    go(costs, &mut Vec::new(), 0.0, &mut best);
    best.1
}

/// Returns how far apart two hues are. They are on a circle, so 0.95 and 0.05 are close.
fn apart(a: f32, b: f32) -> f32 {
    let apart = (a - b).abs();
    apart.min(1.0 - apart)
}

/// Returns the hue of a colour, from 0 to 1. A grey has no hue, and gives 0.
pub fn hue(color: &str) -> f32 {
    let part =
        |at: usize| color.get(at..at + 2).and_then(|two| u8::from_str_radix(two, 16).ok()).unwrap_or(0);
    let [r, g, b] = [1, 3, 5].map(|at| f32::from(part(at)));
    let (most, least) = (r.max(g).max(b), r.min(g).min(b));
    let span = most - least;
    let sixth = match most {
        _ if span == 0.0 => 0.0,
        _ if most == r => (g - b) / span,
        _ if most == g => 2.0 + (b - r) / span,
        _ => 4.0 + (r - g) / span,
    };
    (sixth / 6.0).rem_euclid(1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn theme(name: &str) -> Option<f32> {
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
        let colors = Colors::new(&two_blues, theme);
        assert_ne!(colors.of("#4986e7"), colors.of("#4985e6"));
        assert_eq!((colors.of("#f83a22"), colors.of("#ffffff")), ("red", "green"));
        let many: Vec<_> = (0..9).map(|i| calendar(&format!("#f83a2{i}"))).collect();
        assert_eq!(Colors::new(&many, theme).of("#f83a28"), "red");
    }

    #[test]
    fn a_hue_is_round_the_circle() {
        assert_eq!(["#ff0000", "#00ff00", "#0000ff", "#777777"].map(hue), [0.0, 2.0 / 6.0, 4.0 / 6.0, 0.0]);
        assert!((apart(0.95, 0.05) - 0.1).abs() < 1e-6);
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
        let got: Vec<_> = all(&root).into_iter().map(|one| (one.name, one.color, one.read_only)).collect();
        fs::remove_dir_all(&root).unwrap();
        let is = |name: &str, color: &str, read_only| (name.to_owned(), color.to_owned(), read_only);
        assert_eq!(got, [is("Holidays", "", true), is("Mine", "#4986e7", false), is("c", "", false)]);
        assert!(all(&root).is_empty());
    }
}
