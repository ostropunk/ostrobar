//! Draws the bar's pill in 3D for a terminal: a capsule that is tilted and turned, made of half block
//! characters in 24-bit colour.

use crate::theme_request::ThemeRequest;
use std::{f64::consts::PI, path::Path};

/// The text on the pill. It is an 8-bit PGM picture with the same proportions as the pill. `color_split` is how far
/// along the pill its two colours meet, from 0 to 1.
struct TextPicture<'a> {
    width: usize,
    height: usize,
    color_split: f64,
    pixels: &'a [u8],
}

type Point = [f64; 3];
type Rgb = [f64; 3];

/// How many samples are taken for each dot, in each direction.
const SAMPLES_PER_SIDE: usize = 3;
/// The usual width of the pill, in columns.
pub const DEFAULT_WIDTH: usize = 60;
/// The free space above the pill, in lines, and to the left of it, in columns.
pub const LINES_ABOVE: usize = 1;
pub const COLUMNS_BESIDE: usize = 2;
/// How much the pill is tilted and turned, in degrees.
pub const DEFAULT_POSE: (f64, f64) = (8.0, 22.0);
/// How far the pill has rolled when it stands still, in radians. The text is then a little above the middle,
/// which is where it looks centred.
pub const RESTING_ROLL: f64 = 0.12;
/// A dot is only drawn if the pill covers at least this share of it.
const MIN_COVERAGE: f64 = 0.25;

/// The point where a ray meets the pill, before the pill is rolled.
struct RayHit {
    is_left: bool,
    /// The position along the pill, as a column in the picture of the text, and the angle around the pill.
    column: usize,
    angle: f64,
    shade: f64,
    shine: f64,
}

struct LogoColors {
    left: Rgb,
    right: Rgb,
    left_text: Rgb,
    right_text: Rgb,
    background: Rgb,
}

/// Reads the file with the text on the pill.
pub fn read_text_picture(templates: &Path) -> Result<Vec<u8>, String> {
    let file = templates.join("fastfetch/words.pgm");
    std::fs::read(&file).map_err(|e| format!("{}: {e}", file.display()))
}

fn parse_text_picture(file: &[u8]) -> Option<TextPicture<'_>> {
    let header_end = file.windows(5).position(|window| window == b"\n255\n")?;
    let header = std::str::from_utf8(&file[..header_end]).ok()?;
    let header_words: Vec<_> = header.split_whitespace().collect();
    let color_split = header_words
        .iter()
        .position(|word| *word == "split")
        .and_then(|index| header_words.get(index + 1)?.parse().ok())?;
    let [.., width, height] = header_words[..] else { return None };
    let (width, height): (usize, usize) = (width.parse().ok()?, height.parse().ok()?);
    let pixels = file.get(header_end + 5..)?;
    (width > 0 && height > 0 && pixels.len() >= width * height).then_some(TextPicture {
        width,
        height,
        color_split,
        pixels,
    })
}

fn dot_product(a: Point, b: Point) -> f64 {
    a.iter().zip(b).map(|(a, b)| a * b).sum()
}

fn unit_vector(vector: Point) -> Point {
    let length = dot_product(vector, vector).sqrt();
    vector.map(|part| part / length)
}

/// Returns the rotation of the pill. It is first tilted in the plane of the screen, and then turned around
/// the vertical axis.
fn rotation((tilt, yaw): (f64, f64)) -> [Point; 3] {
    let ((sy, cy), (st, ct)) = (yaw.to_radians().sin_cos(), tilt.to_radians().sin_cos());
    [[cy * ct, -cy * st, sy], [st, ct, 0.0], [-sy * ct, sy * st, cy]]
}

/// Returns where a ray meets a capsule with radius 1 that lies along the x axis. The straight part of the
/// capsule reaches `half_length` in each direction.
fn capsule_hit(origin: Point, direction: Point, half_length: f64) -> Option<Point> {
    let point_at = |distance: f64| [0, 1, 2].map(|i| origin[i] + distance * direction[i]);
    let mut nearest: Option<f64> = None;
    let quadratic = direction[1].powi(2) + direction[2].powi(2);
    if quadratic > 1e-9 {
        let linear = 2.0 * (origin[1] * direction[1] + origin[2] * direction[2]);
        let discriminant = linear * linear - 4.0 * quadratic * (origin[1].powi(2) + origin[2].powi(2) - 1.0);
        let distance = (-linear - discriminant.sqrt()) / (2.0 * quadratic);
        if discriminant >= 0.0 && point_at(distance)[0].abs() <= half_length {
            nearest = Some(distance);
        }
    }
    for center in [-half_length, half_length] {
        let from_center = [origin[0] - center, origin[1], origin[2]];
        let linear = dot_product(from_center, direction);
        let discriminant = linear * linear - dot_product(from_center, from_center) + 1.0;
        let distance = -linear - discriminant.sqrt();
        let is_on_cap = discriminant >= 0.0
            && if center < 0.0 {
                point_at(distance)[0] <= -half_length
            } else {
                point_at(distance)[0] >= half_length
            };
        if is_on_cap && nearest.is_none_or(|nearest| distance < nearest) {
            nearest = Some(distance);
        }
    }
    nearest.map(point_at)
}

/// Returns the lines of the pill standing still. Each line is `width` columns wide.
pub fn draw_still_pill(
    file: &[u8],
    theme_request: &ThemeRequest,
    width: usize,
) -> Result<Vec<String>, String> {
    Ok(LogoPill::new(file, theme_request, width, DEFAULT_POSE)?.frame(RESTING_ROLL))
}

pub struct LogoPill<'a> {
    text_picture: TextPicture<'a>,
    colors: LogoColors,
    /// The rays that meet the pill, for each dot. Every line of text has two rows of dots, one above the
    /// other. When the pill rolls, only the text on it moves, so the rays can be kept.
    ray_hits: Vec<Vec<Vec<RayHit>>>,
}

impl<'a> LogoPill<'a> {
    /// Prepares a pill. `pose` is how much it is tilted and turned, in degrees.
    pub fn new(
        file: &'a [u8],
        theme_request: &ThemeRequest,
        width: usize,
        pose: (f64, f64),
    ) -> Result<Self, String> {
        let text_picture = parse_text_picture(file).ok_or("the logo's words can't be read")?;
        let color_of = |name| theme_request.rgb(name).map(|rgb| rgb.map(f64::from));
        let colors = LogoColors {
            left: color_of("bgHigh")?,
            right: color_of("accent")?,
            left_text: color_of("text")?,
            right_text: color_of("textOnAccent")?,
            background: color_of("bg")?,
        };
        let proportion = text_picture.width as f64 / text_picture.height as f64;
        let rotation = rotation(pose);
        let half_extent = |row: usize| rotation[row][0].abs() * (proportion - 1.0) + 1.0;
        let scale = (width - 1) as f64 / (2.0 * half_extent(0));
        let height = 2 * ((2.0 * half_extent(1) * scale + 1.0) / 2.0).ceil() as usize;
        let hits_at = |dot_position: (usize, usize)| {
            let samples = (0..SAMPLES_PER_SIDE * SAMPLES_PER_SIDE)
                .map(|i| (i % SAMPLES_PER_SIDE, i / SAMPLES_PER_SIDE));
            let sample_position =
                |dot: usize, sample: usize| dot as f64 + (sample as f64 + 0.5) / SAMPLES_PER_SIDE as f64;
            let hits = samples.filter_map(|(x, y)| {
                let x = (sample_position(dot_position.0, x) - width as f64 / 2.0) / scale;
                let y = (height as f64 / 2.0 - sample_position(dot_position.1, y)) / scale;
                cast_ray(&text_picture, &rotation, x, y)
            });
            hits.collect()
        };
        let ray_hits = (0..height).map(|y| (0..width).map(|x| hits_at((x, y))).collect()).collect();
        Ok(Self { text_picture, colors, ray_hits })
    }

    /// Returns the lines of the pill when it has rolled this far, in radians.
    pub fn frame(&self, roll: f64) -> Vec<String> {
        let row_colors =
            |row: &Vec<Vec<RayHit>>| row.iter().map(|hits| self.dot_color(hits, roll)).collect::<Vec<_>>();
        self.ray_hits
            .chunks(2)
            .map(|dot_rows| text_line(&row_colors(&dot_rows[0]), &row_colors(&dot_rows[1])))
            .collect()
    }

    fn dot_color(&self, hits: &[RayHit], roll: f64) -> Option<[u8; 3]> {
        let Self { text_picture, colors, .. } = self;
        let coverage = hits.len() as f64 / (SAMPLES_PER_SIDE * SAMPLES_PER_SIDE) as f64;
        if coverage < MIN_COVERAGE {
            return None;
        }
        let mut sum = [0.0; 3];
        for hit in hits {
            let (base, text_color) =
                if hit.is_left { (colors.left, colors.left_text) } else { (colors.right, colors.right_text) };
            let angle = (hit.angle - roll + PI / 2.0).rem_euclid(PI) - PI / 2.0;
            let row = ((1.0 - angle.sin()) / 2.0 * (text_picture.height - 1) as f64) as usize;
            let text_share = f64::from(text_picture.pixels[row * text_picture.width + hit.column]) / 255.0;
            for i in 0..3 {
                sum[i] += (base[i] + (text_color[i] - base[i]) * text_share) * hit.shade + hit.shine;
            }
        }
        let mix_channel =
            |i: usize| sum[i] / hits.len() as f64 * coverage + colors.background[i] * (1.0 - coverage);
        Some([0, 1, 2].map(|i| mix_channel(i).round().min(255.0) as u8))
    }
}

fn cast_ray(text_picture: &TextPicture, rotation: &[Point; 3], x: f64, y: f64) -> Option<RayHit> {
    // Converts a direction or a point from the screen's axes to the pill's own.
    let to_pill_axes =
        |vector: Point| [0, 1, 2].map(|i| (0..3).map(|row| rotation[row][i] * vector[row]).sum::<f64>());
    let proportion = text_picture.width as f64 / text_picture.height as f64;
    let half_length = proportion - 1.0;
    let point = capsule_hit(to_pill_axes([x, y, 50.0]), to_pill_axes([0.0, 0.0, -1.0]), half_length)?;
    let pill_normal = unit_vector([point[0] - point[0].clamp(-half_length, half_length), point[1], point[2]]);
    let screen_normal = [0, 1, 2].map(|row| dot_product(rotation[row], pill_normal));
    let light = unit_vector([-0.45, 0.65, 0.6]);
    let position = (point[0] / proportion + 1.0) / 2.0;
    Some(RayHit {
        is_left: position < text_picture.color_split,
        column: ((position * (text_picture.width - 1) as f64) as usize).min(text_picture.width - 1),
        angle: point[1].atan2(point[2]),
        shade: 0.5 + 0.6 * dot_product(screen_normal, light).max(0.0),
        shine: 70.0
            * dot_product(screen_normal, unit_vector([light[0], light[1], light[2] + 1.0])).max(0.0).powi(36),
    })
}

/// Returns two rows of dots as one line of text.
fn text_line(above: &[Option<[u8; 3]>], below: &[Option<[u8; 3]>]) -> String {
    let rgb = |[r, g, b]: [u8; 3]| format!("{r};{g};{b}");
    let (mut text, mut last_code) = (String::new(), String::new());
    for dot_pair in above.iter().zip(below) {
        let (code, block) = match dot_pair {
            (Some(a), Some(b)) => (format!("\x1b[38;2;{};48;2;{}m", rgb(*a), rgb(*b)), '▀'),
            (Some(a), None) => (format!("\x1b[49;38;2;{}m", rgb(*a)), '▀'),
            (None, Some(b)) => (format!("\x1b[49;38;2;{}m", rgb(*b)), '▄'),
            (None, None) => ("\x1b[0m".into(), ' '),
        };
        if code != last_code {
            text.push_str(&code);
            last_code = code;
        }
        text.push(block);
    }
    text + "\x1b[0m"
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;
    use crate::theme_request::tests::sample_theme_request;

    #[test]
    fn every_line_has_the_given_width() {
        let picture_file =
            std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../../theming/fastfetch/words.pgm")).unwrap();
        let lines =
            draw_still_pill(&picture_file, &sample_theme_request("nord/dark", false, "#ff8000"), 60).unwrap();
        assert_eq!(lines.len(), 12);
        for line in lines {
            let column_count: usize = line
                .split('\x1b')
                .map(|part| part.split_once('m').map_or(0, |(_, text)| text.chars().count()))
                .sum();
            assert_eq!(column_count, 60);
        }
        assert!(
            draw_still_pill(b"P5\n2 2\n255\n", &sample_theme_request("nord/dark", false, "#ff8000"), 60)
                .is_err()
        );
    }
}
