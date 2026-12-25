//! Finds out whether others see the prompter, by looking.
//!
//! A setting only says what should be hidden. Whether it is depends on the compositor, on a plugin that may be missing or too
//! old, and on rules that another program can change. So the prompter takes a picture of the screen, in the same way as
//! others do, while its box shows stripes in place of the text. A strip below the box, which isn't hidden, shows the same
//! stripes. If the picture shows the strip but not the box, captures don't show the text.

use ostrobar_compositor::{
    self as compositor, Area,
    picture::{Picture, capture_screen},
};
use std::{
    fs, io, thread,
    time::{Duration, Instant},
};

/// How many stripes there are, every other light and every other dark.
pub const STRIPE_COUNT: u32 = 16;
/// How long to wait until the strip is seen. Hyprland can take a while to fade in a new layer.
const CHECK_TIME_LIMIT: Duration = Duration::from_secs(4);
const TIME_BETWEEN_PICTURES: Duration = Duration::from_millis(100);
/// How many pictures after each other must agree.
const PICTURE_COUNT: usize = 2;
/// How much lighter than its neighbour a stripe must be, from 0 to 255. The strip must be seen clearly. For the box, a trace
/// is enough to say that others see it.
const CLEAR_DIFFERENCE: i32 = 40;
const TRACE_DIFFERENCE: i32 = 4;
/// What is darker than this, from 0 to 255, is black.
const BLACK_LIGHTNESS: i32 = 6;

/// Who sees the text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Audience {
    Nobody,
    /// Captures don't show the text, but they may show a black box in its place.
    NobodyButBlackBox,
    /// A program that records past the compositor is running.
    RunningRecording,
    /// Another screen shows the same picture, such as a projector.
    OtherScreen,
    Everybody,
    /// It couldn't be checked, so others may see the text.
    Unknown,
}

impl Audience {
    pub fn may_see_text(self) -> bool {
        !matches!(self, Self::Nobody | Self::NobodyButBlackBox)
    }

    /// Returns who sees the text when what the pictures can't show is counted too. None in `surroundings` is something that
    /// isn't known.
    pub fn in_surroundings(self, surroundings: Surroundings) -> Self {
        match surroundings {
            Surroundings { is_recorded_directly: Some(true), .. } => Self::RunningRecording,
            Surroundings { is_mirrored: Some(true), .. } => Self::OtherScreen,
            _ if self.may_see_text() => self,
            Surroundings { is_recorded_directly: Some(false), is_mirrored: Some(false) } => self,
            _ => Self::Unknown,
        }
    }
}

/// Ways to see the text that pictures of the screen don't show. None is what isn't known.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Surroundings {
    pub is_recorded_directly: Option<bool>,
    pub is_mirrored: Option<bool>,
}

impl Surroundings {
    pub fn of_screen(screen: &str) -> Self {
        let is_mirrored = compositor::current().and_then(|compositor| compositor.is_mirrored(screen).ok());
        Self { is_recorded_directly: is_recorded_directly().ok(), is_mirrored }
    }
}

/// Where the box and the strip are on the screen, and the size of the screen, all in the desktop's own pixels.
#[derive(Debug, Clone, Copy)]
pub struct Places {
    pub text_box: Area,
    pub strip: Area,
    pub screen_size: (i64, i64),
}

/// Takes pictures of the screen until it is clear whether they show the box. This can take some seconds.
pub fn check_captures(screen: &str, places: Places) -> Audience {
    let deadline = Instant::now() + CHECK_TIME_LIMIT;
    let mut last_error = None;
    let mut answers = Vec::new();
    while Instant::now() < deadline && answers.len() < PICTURE_COUNT {
        match capture_screen(screen) {
            Ok(picture) => match judge(&picture, places) {
                Some(Audience::Everybody) => return Audience::Everybody,
                Some(answer) => answers.push(answer),
                None => {}
            },
            Err(e) => last_error = Some(e),
        }
        thread::sleep(TIME_BETWEEN_PICTURES);
    }
    if answers.len() < PICTURE_COUNT {
        let reason =
            last_error.map_or_else(|| "the picture doesn't show the strip".into(), |e| e.to_string());
        eprintln!("ostrobar prompter: it can't be checked what others see: {reason}");
        return Audience::Unknown;
    }
    let has_black_box = answers.contains(&Audience::NobodyButBlackBox);
    if has_black_box { Audience::NobodyButBlackBox } else { Audience::Nobody }
}

/// Returns None if the picture doesn't show the strip, because then it says nothing about the box.
fn judge(picture: &Picture, places: Places) -> Option<Audience> {
    let strip = stripe_lightness(picture, places.strip, places.screen_size)?;
    if !has_stripes(&strip, CLEAR_DIFFERENCE) {
        return None;
    }
    let text_box = stripe_lightness(picture, places.text_box, places.screen_size)?;
    Some(if has_stripes(&text_box, TRACE_DIFFERENCE) {
        Audience::Everybody
    } else if text_box.iter().all(|lightness| *lightness < BLACK_LIGHTNESS) {
        Audience::NobodyButBlackBox
    } else {
        Audience::Nobody
    })
}

/// Returns how light the picture is in the middle of each stripe in an area. None if the area isn't in the picture.
fn stripe_lightness(picture: &Picture, area: Area, screen_size: (i64, i64)) -> Option<Vec<i32>> {
    let to_pixel = |place: f64, screen_length: i64, picture_length: u32| {
        (place * f64::from(picture_length) / screen_length.max(1) as f64) as u32
    };
    let y = to_pixel(area.y as f64 + area.height as f64 / 2.0, screen_size.1, picture.height);
    let stripe_width = area.width as f64 / f64::from(STRIPE_COUNT);
    let lightness_of = |stripe: u32| {
        let middle = area.x as f64 + (f64::from(stripe) + 0.5) * stripe_width;
        let color = picture.color_at(to_pixel(middle, screen_size.0, picture.width), y)?;
        Some(color.into_iter().map(i32::from).sum::<i32>() / 3)
    };
    (0..STRIPE_COUNT).map(lightness_of).collect()
}

/// Whether every stripe differs from the next, in turns lighter and darker. In a picture that only gets lighter from left to
/// right they don't take turns.
fn has_stripes(lightness: &[i32], min_difference: i32) -> bool {
    let differences: Vec<_> = lightness.windows(2).map(|pair| pair[0] - pair[1]).collect();
    [1, -1].iter().any(|first_sign| {
        let signs = [*first_sign, -first_sign].into_iter().cycle();
        differences.iter().zip(signs).all(|(difference, sign)| difference * sign >= min_difference)
    })
}

/// Whether a program is running that reads the screen past the compositor. This knows gpu-screen-recorder and ffmpeg.
fn is_recorded_directly() -> io::Result<bool> {
    for entry in fs::read_dir("/proc")?.flatten() {
        let is_process = entry.file_name().to_string_lossy().bytes().all(|byte| byte.is_ascii_digit());
        // A process that has just ended has no command any more.
        if is_process
            && fs::read(entry.path().join("cmdline")).is_ok_and(|command| records_directly(&command))
        {
            return Ok(true);
        }
    }
    Ok(false)
}

/// `command` is what the kernel says that a program was started with: the arguments, with a zero after each.
fn records_directly(command: &[u8]) -> bool {
    let arguments: Vec<_> = command.split(|byte| *byte == 0).map(String::from_utf8_lossy).collect();
    let program = arguments[0].rsplit('/').next().unwrap_or_default();
    match program {
        "gpu-screen-recorder" => {
            let source = arguments.iter().skip_while(|argument| *argument != "-w").nth(1);
            // Without a source it only lists what it can record.
            source.is_some_and(|source| source != "portal")
        }
        "ffmpeg" => arguments.iter().any(|argument| argument == "kmsgrab"),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PLACES: Places = Places {
        text_box: Area { x: 200, y: 0, width: 400, height: 100 },
        strip: Area { x: 200, y: 100, width: 400, height: 8 },
        screen_size: (800, 200),
    };

    /// A picture of the screen at twice its size. The functions return the colour at a place on the screen.
    fn picture_of(text_box: impl Fn(i64) -> [u8; 3], strip: impl Fn(i64) -> [u8; 3]) -> Picture {
        let mut pixels = Vec::new();
        for y in 0..400_i64 {
            for x in 0..1600_i64 {
                let color = match (x / 2, y / 2) {
                    (200..600, 0..100) => text_box(x / 2),
                    (200..600, 100..108) => strip(x / 2),
                    (x, _) => [(x / 4) as u8, 90, 40],
                };
                pixels.extend([color[0], color[1], color[2], 255]);
            }
        }
        Picture::new(1600, 400, pixels).unwrap()
    }

    fn stripes(x: i64) -> [u8; 3] {
        if (x - 200) / 25 % 2 == 0 { [230, 220, 200] } else { [30, 40, 45] }
    }

    #[test]
    fn stripes_in_the_picture_mean_that_others_see_the_text() {
        assert_eq!(judge(&picture_of(stripes, stripes), PLACES), Some(Audience::Everybody));
        let faint = |x| stripes(x).map(|channel| 100 + channel / 20);
        assert_eq!(
            judge(&picture_of(faint, stripes), PLACES),
            Some(Audience::Everybody),
            "a trace is enough"
        );
    }

    #[test]
    fn what_is_behind_or_a_black_box_means_that_they_dont() {
        let wallpaper = |x: i64| [((x - 200) / 2) as u8; 3];
        assert_eq!(judge(&picture_of(wallpaper, stripes), PLACES), Some(Audience::Nobody));
        assert_eq!(judge(&picture_of(|_| [0; 3], stripes), PLACES), Some(Audience::NobodyButBlackBox));
    }

    /// The picture was taken before anything was drawn, or the strip is hidden too.
    #[test]
    fn a_picture_without_the_strip_says_nothing() {
        for color in [[0; 3], [120; 3]] {
            assert_eq!(judge(&picture_of(|_| color, |_| color), PLACES), None);
        }
        let small_picture = Picture::new(0, 0, Vec::new()).unwrap();
        assert_eq!(judge(&small_picture, PLACES), None);
    }

    #[test]
    fn only_what_is_known_to_be_hidden_starts_at_once() {
        let audiences =
            [Audience::Unknown, Audience::Everybody, Audience::RunningRecording, Audience::OtherScreen];
        assert!(audiences.into_iter().all(Audience::may_see_text));
        assert!(!Audience::Nobody.may_see_text() && !Audience::NobodyButBlackBox.may_see_text());
    }

    #[test]
    fn what_the_pictures_dont_show_counts_too() {
        let in_surroundings = |audience: Audience, is_recorded_directly, is_mirrored| {
            audience.in_surroundings(Surroundings { is_recorded_directly, is_mirrored })
        };
        let nobody = |is_recorded, is_mirrored| in_surroundings(Audience::Nobody, is_recorded, is_mirrored);
        assert_eq!(nobody(Some(false), Some(false)), Audience::Nobody);
        assert_eq!(nobody(Some(true), None), Audience::RunningRecording);
        assert_eq!(nobody(None, Some(true)), Audience::OtherScreen);
        assert_eq!([nobody(None, Some(false)), nobody(Some(false), None)], [Audience::Unknown; 2]);
        assert_eq!(in_surroundings(Audience::Everybody, Some(false), None), Audience::Everybody);
    }

    #[test]
    fn recorders_that_read_the_screen_directly_are_found() {
        let is_direct = |command: &str| records_directly(command.replace(' ', "\0").as_bytes());
        assert!(is_direct("/usr/bin/gpu-screen-recorder -w DP-1 -f 60"));
        assert!(is_direct("gpu-screen-recorder -f 60 -w region -region 10x10+0+0"));
        assert!(is_direct("ffmpeg -device /dev/dri/card0 -f kmsgrab -i -"));
        assert!(!is_direct("gpu-screen-recorder -w portal -restore-portal-session yes"));
        assert!(!is_direct("gpu-screen-recorder --list-capture-options"));
        assert!(!is_direct("ffmpeg -i film.mkv") && !is_direct("vim gpu-screen-recorder") && !is_direct(""));
    }
}
