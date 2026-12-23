//! Draws the bar's pill in 3D for a terminal: a capsule that is tilted and turned, made of half block
//! characters in 24-bit colour.

use crate::order::Order;
use std::{f64::consts::PI, path::Path};

/// The text on the pill. It is an 8-bit PGM picture with the same proportions as the pill. `split` is how far
/// along the pill its two colours meet, from 0 to 1.
struct Words<'a> {
    width: usize,
    height: usize,
    split: f64,
    dots: &'a [u8],
}

type Point = [f64; 3];
type Rgb = [f64; 3];

/// How many samples are taken for each dot, in each direction.
const SAMPLES: usize = 3;
/// The usual width of the pill, in columns.
pub const WIDTH: usize = 60;
/// The free space above the pill, in lines, and to the left of it, in columns.
pub const ABOVE: usize = 1;
pub const BESIDE: usize = 2;
/// How much the pill is tilted and turned, in degrees.
pub const POSE: (f64, f64) = (8.0, 22.0);
/// How far the pill has rolled when it stands still, in radians. The text is then a little above the middle,
/// which is where it looks centred.
pub const REST: f64 = 0.12;
/// A dot is only drawn if the pill covers at least this share of it.
const COVERED: f64 = 0.25;

/// The point where a ray meets the pill, before the pill is rolled.
struct Hit {
    left: bool,
    /// The position along the pill, as a column in the picture of the text, and the angle around the pill.
    column: usize,
    angle: f64,
    shade: f64,
    shine: f64,
}

struct Look {
    left: Rgb,
    right: Rgb,
    left_text: Rgb,
    right_text: Rgb,
    bg: Rgb,
}

/// Reads the file with the text on the pill.
pub fn words(templates: &Path) -> Result<Vec<u8>, String> {
    let file = templates.join("fastfetch/words.pgm");
    std::fs::read(&file).map_err(|e| format!("{}: {e}", file.display()))
}

fn read(file: &[u8]) -> Option<Words<'_>> {
    let end = file.windows(5).position(|five| five == b"\n255\n")?;
    let head = std::str::from_utf8(&file[..end]).ok()?;
    let all: Vec<_> = head.split_whitespace().collect();
    let split = all.iter().position(|word| *word == "split").and_then(|i| all.get(i + 1)?.parse().ok())?;
    let [.., width, height] = all[..] else { return None };
    let (width, height): (usize, usize) = (width.parse().ok()?, height.parse().ok()?);
    let dots = file.get(end + 5..)?;
    (width > 0 && height > 0 && dots.len() >= width * height).then_some(Words { width, height, split, dots })
}

fn dot(a: Point, b: Point) -> f64 {
    a.iter().zip(b).map(|(a, b)| a * b).sum()
}

fn unit(v: Point) -> Point {
    let long = dot(v, v).sqrt();
    v.map(|part| part / long)
}

/// Returns the rotation of the pill. It is first tilted in the plane of the screen, and then turned around
/// the vertical axis.
fn posed((tilt, yaw): (f64, f64)) -> [Point; 3] {
    let ((sy, cy), (st, ct)) = (yaw.to_radians().sin_cos(), tilt.to_radians().sin_cos());
    [[cy * ct, -cy * st, sy], [st, ct, 0.0], [-sy * ct, sy * st, cy]]
}

/// Returns where a ray meets a capsule with radius 1 that lies along the x axis. The straight part of the
/// capsule reaches `end` in each direction.
fn meets(from: Point, along: Point, end: f64) -> Option<Point> {
    let at = |t: f64| [0, 1, 2].map(|i| from[i] + t * along[i]);
    let mut best: Option<f64> = None;
    let a = along[1].powi(2) + along[2].powi(2);
    if a > 1e-9 {
        let b = 2.0 * (from[1] * along[1] + from[2] * along[2]);
        let inside = b * b - 4.0 * a * (from[1].powi(2) + from[2].powi(2) - 1.0);
        let t = (-b - inside.sqrt()) / (2.0 * a);
        if inside >= 0.0 && at(t)[0].abs() <= end {
            best = Some(t);
        }
    }
    for middle in [-end, end] {
        let to = [from[0] - middle, from[1], from[2]];
        let b = dot(to, along);
        let inside = b * b - dot(to, to) + 1.0;
        let t = -b - inside.sqrt();
        let beyond = inside >= 0.0 && if middle < 0.0 { at(t)[0] <= -end } else { at(t)[0] >= end };
        if beyond && best.is_none_or(|best| t < best) {
            best = Some(t);
        }
    }
    best.map(at)
}

/// Returns the lines of the pill standing still. Each line is `width` columns wide.
pub fn draw(file: &[u8], order: &Order, width: usize) -> Result<Vec<String>, String> {
    Ok(Pill::new(file, order, width, POSE)?.frame(REST))
}

pub struct Pill<'a> {
    words: Words<'a>,
    look: Look,
    /// The rays that meet the pill, for each dot. Every line of text has two rows of dots, one above the
    /// other. When the pill rolls, only the text on it moves, so the rays can be kept.
    dots: Vec<Vec<Vec<Hit>>>,
}

impl<'a> Pill<'a> {
    /// Prepares a pill. `pose` is how much it is tilted and turned, in degrees.
    pub fn new(file: &'a [u8], order: &Order, width: usize, pose: (f64, f64)) -> Result<Self, String> {
        let words = read(file).ok_or("the logo's words can't be read")?;
        let of = |name| order.rgb(name).map(|rgb| rgb.map(f64::from));
        let look = Look {
            left: of("bgHigh")?,
            right: of("accent")?,
            left_text: of("text")?,
            right_text: of("textOnAccent")?,
            bg: of("bg")?,
        };
        let long = words.width as f64 / words.height as f64;
        let pose = posed(pose);
        let half = |row: usize| pose[row][0].abs() * (long - 1.0) + 1.0;
        let scale = (width - 1) as f64 / (2.0 * half(0));
        let height = 2 * ((2.0 * half(1) * scale + 1.0) / 2.0).ceil() as usize;
        let rays = |at: (usize, usize)| {
            let samples = (0..SAMPLES * SAMPLES).map(|i| (i % SAMPLES, i / SAMPLES));
            let place = |dot: usize, sample: usize| dot as f64 + (sample as f64 + 0.5) / SAMPLES as f64;
            let hits = samples.filter_map(|(x, y)| {
                let x = (place(at.0, x) - width as f64 / 2.0) / scale;
                let y = (height as f64 / 2.0 - place(at.1, y)) / scale;
                hit(&words, &pose, x, y)
            });
            hits.collect()
        };
        let dots = (0..height).map(|y| (0..width).map(|x| rays((x, y))).collect()).collect();
        Ok(Self { words, look, dots })
    }

    /// Returns the lines of the pill when it has rolled this far, in radians.
    pub fn frame(&self, rolled: f64) -> Vec<String> {
        let colors =
            |row: &Vec<Vec<Hit>>| row.iter().map(|hits| self.color(hits, rolled)).collect::<Vec<_>>();
        self.dots.chunks(2).map(|two| line(&colors(&two[0]), &colors(&two[1]))).collect()
    }

    fn color(&self, hits: &[Hit], rolled: f64) -> Option<[u8; 3]> {
        let Self { words, look, .. } = self;
        let cover = hits.len() as f64 / (SAMPLES * SAMPLES) as f64;
        if cover < COVERED {
            return None;
        }
        let mut sum = [0.0; 3];
        for hit in hits {
            let (base, ink) =
                if hit.left { (look.left, look.left_text) } else { (look.right, look.right_text) };
            let round = (hit.angle - rolled + PI / 2.0).rem_euclid(PI) - PI / 2.0;
            let row = ((1.0 - round.sin()) / 2.0 * (words.height - 1) as f64) as usize;
            let ink_here = f64::from(words.dots[row * words.width + hit.column]) / 255.0;
            for i in 0..3 {
                sum[i] += (base[i] + (ink[i] - base[i]) * ink_here) * hit.shade + hit.shine;
            }
        }
        let mixed = |i: usize| sum[i] / hits.len() as f64 * cover + look.bg[i] * (1.0 - cover);
        Some([0, 1, 2].map(|i| mixed(i).round().min(255.0) as u8))
    }
}

fn hit(words: &Words, pose: &[Point; 3], x: f64, y: f64) -> Option<Hit> {
    // Converts a direction or a point from the screen's axes to the pill's own.
    let turned = |v: Point| [0, 1, 2].map(|i| (0..3).map(|row| pose[row][i] * v[row]).sum::<f64>());
    let long = words.width as f64 / words.height as f64;
    let end = long - 1.0;
    let place = meets(turned([x, y, 50.0]), turned([0.0, 0.0, -1.0]), end)?;
    let out = unit([place[0] - place[0].clamp(-end, end), place[1], place[2]]);
    let out = [0, 1, 2].map(|row| dot(pose[row], out));
    let light = unit([-0.45, 0.65, 0.6]);
    let along = (place[0] / long + 1.0) / 2.0;
    Some(Hit {
        left: along < words.split,
        column: ((along * (words.width - 1) as f64) as usize).min(words.width - 1),
        angle: place[1].atan2(place[2]),
        shade: 0.5 + 0.6 * dot(out, light).max(0.0),
        shine: 70.0 * dot(out, unit([light[0], light[1], light[2] + 1.0])).max(0.0).powi(36),
    })
}

/// Returns two rows of dots as one line of text.
fn line(above: &[Option<[u8; 3]>], below: &[Option<[u8; 3]>]) -> String {
    let rgb = |[r, g, b]: [u8; 3]| format!("{r};{g};{b}");
    let (mut out, mut last) = (String::new(), String::new());
    for dots in above.iter().zip(below) {
        let (code, sign) = match dots {
            (Some(a), Some(b)) => (format!("\x1b[38;2;{};48;2;{}m", rgb(*a), rgb(*b)), '▀'),
            (Some(a), None) => (format!("\x1b[49;38;2;{}m", rgb(*a)), '▀'),
            (None, Some(b)) => (format!("\x1b[49;38;2;{}m", rgb(*b)), '▄'),
            (None, None) => ("\x1b[0m".into(), ' '),
        };
        if code != last {
            out.push_str(&code);
            last = code;
        }
        out.push(sign);
    }
    out + "\x1b[0m"
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;
    use crate::order::tests::order;

    #[test]
    fn every_line_is_as_wide_as_it_says() {
        let file =
            std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../../theming/fastfetch/words.pgm")).unwrap();
        let lines = draw(&file, &order("nord/dark", false, "#ff8000"), 60).unwrap();
        assert_eq!(lines.len(), 12);
        for line in lines {
            let signs: usize = line
                .split('\x1b')
                .map(|part| part.split_once('m').map_or(0, |(_, s)| s.chars().count()))
                .sum();
            assert_eq!(signs, 60);
        }
        assert!(draw(b"P5\n2 2\n255\n", &order("nord/dark", false, "#ff8000"), 60).is_err());
    }
}
