//! The calendars there are: folders that vdirsyncer keeps in step with a server and khal reads.

use crate::agenda::rgb;
use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
};

/// The theme's colours for calendars.
const ACCENTS: [&str; 7] = ["red", "orange", "yellow", "green", "aqua", "blue", "purple"];
/// One without a colour of its own.
const PLAIN: &str = "green";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Calendar {
    pub folder: PathBuf,
    pub name: String,
    pub color: String,
    /// Google's own (holidays, birthdays) can't be written to.
    pub read_only: bool,
}

/// In the order of their folders' names, also those with nothing on just now: so each keeps its colour.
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

/// Each calendar's colour in the theme: one each while there are enough, changed as little as they can be.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Colors(HashMap<String, &'static str>);

impl Colors {
    /// `theme`: its colours by name, "#rrggbb".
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

/// The choice with the least change in all. (Seven calendars: 5040 ways.)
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

/// Two hues, round the circle.
fn apart(a: f32, b: f32) -> f32 {
    let apart = (a - b).abs();
    apart.min(1.0 - apart)
}

/// From 0 to 1; a grey has none, and is 0.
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
