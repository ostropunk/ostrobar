//! `ostrobar fetch`: runs fastfetch with the bar's pill as its logo. The pill rolls for a moment and then
//! stops.

use crate::{
    desk::write,
    logo::{self, ABOVE, BESIDE, Pill, REST},
    order::Order,
};
use ostrobar_core::{
    folders::Folders,
    programs::{is_installed, quoted},
    setup::Setup,
};
use rustix::termios::{
    LocalModes, OptionalActions, SpecialCodeIndex, Termios, tcgetattr, tcgetwinsize, tcsetattr,
};
use std::{
    env,
    f64::consts::PI,
    io::{self, IsTerminal, Read, Stdin, Write},
    os::unix::process::CommandExt,
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

const HELP: &str = "ostrobar fetch [options] [-- what fastfetch is to have]
fastfetch, its logo the bar's pill, which rolls until it settles

  --loop              rolls on until a key is pressed
  --print             the pill alone, still: for a fastfetch config of your own
  --spin              the pill alone, rolling
  --theme NAME        everforest/light: another theme than the bar's
  --width 60          the pill's, in columns
  --turns 1           how far it rolls
  --seconds 2.4       how long that takes; with --loop: half a turn
  --tilt 8 --yaw 22   how it lies, in degrees";
const FRAMES_A_SECOND: f64 = 30.0;
const NARROWEST: usize = 16;

#[derive(Debug, PartialEq)]
struct Asked {
    theme: Option<String>,
    width: usize,
    turns: f64,
    seconds: f64,
    tilt: f64,
    yaw: f64,
    /// `--loop`
    on_and_on: bool,
    /// `--print`
    still: bool,
    /// `--spin`
    alone: bool,
    /// The options for fastfetch, which come after `--`.
    fastfetchs: Vec<String>,
}

/// Where the pill is on the screen: how many lines above the cursor it starts, and at which column.
#[derive(Clone, Copy)]
struct At {
    up: usize,
    column: usize,
}

pub fn run(given: &[String]) -> Result<(), String> {
    if given.iter().any(|word| word == "--help" || word == "-h") {
        println!("{HELP}");
        return Ok(());
    }
    let asked = read(given)?;
    let folders = Folders::of_this_program()?;
    let words = logo::words(&folders.templates())?;
    let order = order(folders.clone(), asked.theme.as_deref())?;
    let pill = Pill::new(&words, &order, asked.width, (asked.tilt, asked.yaw))?;
    let still = pill.frame(REST);
    if asked.still || asked.alone {
        println!("{}", still.join("\n"));
        let at = At { up: still.len(), column: 0 };
        match (asked.still, asked.on_and_on) {
            (true, _) => eprintln!("\"width\": {}, \"height\": {}", asked.width, still.len()),
            (_, true) => roll_on(&pill, &asked, at),
            _ => settle(&pill, &asked, at),
        }
        return Ok(());
    }
    if !is_installed("fastfetch") {
        println!("{}", still.join("\n"));
        return Err("fastfetch isn't installed (sudo pacman -S fastfetch): the pill alone".into());
    }
    let logo = folders.state.join("fetch-logo.txt");
    write(&logo, &(still.join("\n") + "\n"))?;
    let fastfetch = fastfetch(&logo.display().to_string(), &asked, still.len());
    if asked.on_and_on {
        above_it(&pill, &asked, &fastfetch, &still)
    } else {
        before_it(&pill, &asked, &fastfetch, &still)
    }
}

fn read(given: &[String]) -> Result<Asked, String> {
    let (own, fastfetchs) = match given.iter().position(|word| word == "--") {
        Some(at) => (&given[..at], given[at + 1..].to_vec()),
        None => (given, Vec::new()),
    };
    let mut asked = Asked {
        theme: None,
        width: logo::WIDTH,
        turns: 1.0,
        seconds: 2.4,
        tilt: logo::POSE.0,
        yaw: logo::POSE.1,
        on_and_on: false,
        still: false,
        alone: false,
        fastfetchs,
    };
    let mut words = own.iter();
    while let Some(word) = words.next() {
        let mut value = || words.next().ok_or_else(|| format!("{word}: of what?"));
        let number = |said: &String| {
            let number = said.parse::<f64>().ok().filter(|n| n.is_finite());
            number.ok_or_else(|| format!("{word}: \"{said}\" isn't a number"))
        };
        match word.as_str() {
            "--loop" => asked.on_and_on = true,
            "--print" => asked.still = true,
            "--spin" => asked.alone = true,
            "--theme" => asked.theme = Some(value()?.clone()),
            "--width" => asked.width = (number(value()?)? as usize).clamp(NARROWEST, 500),
            "--turns" => asked.turns = number(value()?)?,
            "--seconds" => asked.seconds = number(value()?)?.clamp(0.0, 3600.0),
            "--tilt" => asked.tilt = number(value()?)?,
            "--yaw" => asked.yaw = number(value()?)?,
            _ => return Err(format!("no \"{word}\" (ostrobar fetch --help)")),
        }
    }
    Ok(asked)
}

/// Returns the colours of a theme, or of the bar's current theme if none is given.
fn order(folders: Folders, theme: Option<&str>) -> Result<Order, String> {
    let mut setup = Setup::read(folders);
    if let Some(theme) = theme {
        setup.wear(theme)?;
    }
    serde_json::from_value(setup.for_apps(None)).map_err(|e| e.to_string())
}

fn fastfetch(logo: &str, asked: &Asked, lines: usize) -> Vec<String> {
    let (width, lines) = (asked.width.to_string(), lines.to_string());
    let (above, beside) = (ABOVE.to_string(), BESIDE.to_string());
    let own = [
        ["--logo-type", "file-raw"],
        ["--logo", logo],
        ["--logo-width", &width],
        ["--logo-height", &lines],
        ["--logo-padding-top", &above],
        ["--logo-padding-left", &beside],
    ];
    let own = own.iter().flatten().map(|word| (*word).to_owned());
    ["fastfetch".to_owned()].into_iter().chain(own).chain(asked.fastfetchs.iter().cloned()).collect()
}

/// Lets the pill roll first, and then writes fastfetch's output over it. fastfetch replaces this program, so
/// that it finds the user's own shell when it looks for the program that started it.
fn before_it(pill: &Pill, asked: &Asked, fastfetch: &[String], still: &[String]) -> Result<(), String> {
    if asked.seconds > 0.0 && rows().is_some_and(|rows| still.len() + ABOVE < rows) {
        let beside = " ".repeat(BESIDE);
        let lines: String = still.iter().map(|line| format!("{beside}{line}\n")).collect();
        print!("{}{lines}", "\n".repeat(ABOVE));
        settle(pill, asked, At { up: still.len(), column: BESIDE });
        print!("\x1b[{}A\r", still.len() + ABOVE);
        _ = io::stdout().flush();
    }
    let why = Command::new(&fastfetch[0]).args(&fastfetch[1..]).exec();
    Err(format!("fastfetch can't be started: {why}"))
}

/// Runs fastfetch first, and then lets the pill roll on top of what it wrote. fastfetch is started by a
/// shell, so that it reports the user's shell here too.
fn above_it(pill: &Pill, asked: &Asked, fastfetch: &[String], still: &[String]) -> Result<(), String> {
    let shell = env::var("SHELL").ok().filter(|shell| !shell.is_empty()).unwrap_or_else(|| "/bin/sh".into());
    let words: Vec<_> = fastfetch.iter().map(|word| quoted(word)).collect();
    // The extra command at the end is needed, because a shell that only runs one command is replaced by that
    // command.
    let line = format!("{} --pipe false; true", words.join(" "));
    let said = Command::new(shell).args(["-c", &line]).stderr(Stdio::inherit()).output();
    let said = said.map_err(|e| format!("fastfetch can't be started: {e}"))?;
    let said = String::from_utf8_lossy(&said.stdout);
    let said = said.trim_end_matches('\n');
    println!("{said}");
    let lines = said.lines().count();
    if rows().is_some_and(|rows| lines < rows && still.len() + ABOVE < rows) {
        roll_on(pill, asked, At { up: lines.saturating_sub(ABOVE), column: BESIDE });
    }
    Ok(())
}

/// Returns the height of the terminal in lines, or None if the output isn't a terminal.
fn rows() -> Option<usize> {
    let out = io::stdout();
    out.is_terminal().then(|| tcgetwinsize(&out).ok()).flatten().map(|size| usize::from(size.ws_row))
}

/// Rolls the pill, quickly at first and then slower until it stops.
fn settle(pill: &Pill, asked: &Asked, at: At) {
    let frames = (asked.seconds * FRAMES_A_SECOND).max(2.0) as u32;
    for frame in 0..=frames {
        let left = (1.0 - f64::from(frame) / f64::from(frames)).powi(3);
        timed(|| draw(&pill.frame(REST - asked.turns * 2.0 * PI * left), at));
    }
}

/// Rolls the pill until a key is pressed, and then on until its front is visible. The pill looks the same
/// after every half turn, so each frame of a half turn is only made once.
fn roll_on(pill: &Pill, asked: &Asked, at: At) {
    let keys = Keys::new();
    let count = (asked.seconds * FRAMES_A_SECOND).max(8.0) as usize;
    let mut made: Vec<Vec<String>> = Vec::new();
    let mut stops = false;
    for frame in (0..count).cycle() {
        if frame == 0 && stops {
            break;
        }
        if made.len() == frame {
            made.push(pill.frame(REST - PI + PI * frame as f64 / count as f64));
        }
        timed(|| draw(&made[frame], at));
        stops |= keys.pressed();
    }
    draw(&pill.frame(REST), at);
}

fn timed(frame: impl FnOnce()) {
    let started = Instant::now();
    frame();
    thread::sleep(Duration::from_secs_f64(1.0 / FRAMES_A_SECOND).saturating_sub(started.elapsed()));
}

/// Draws all lines at once in their place. The cursor stays where it was.
fn draw(lines: &[String], at: At) {
    let side = if at.column > 0 { format!("\x1b[{}C", at.column) } else { String::new() };
    let lines: String = lines.iter().map(|line| format!("\r{side}{line}\x1b[1B")).collect();
    print!("\x1b[?2026h\x1b7\x1b[{}A{lines}\x1b8\x1b[?2026l", at.up);
    _ = io::stdout().flush();
}

/// Reads key presses without waiting for Enter and without showing them. Ctrl+C also counts as a key press.
/// The terminal gets its earlier settings back when this is dropped.
struct Keys {
    input: Stdin,
    before: Option<Termios>,
}

impl Keys {
    fn new() -> Self {
        let input = io::stdin();
        let before = tcgetattr(&input).ok();
        if let Some(mut bare) = before.clone() {
            bare.local_modes.remove(LocalModes::ICANON | LocalModes::ECHO | LocalModes::ISIG);
            // A read returns at once, even if no key has been pressed.
            bare.special_codes[SpecialCodeIndex::VMIN] = 0;
            bare.special_codes[SpecialCodeIndex::VTIME] = 0;
            _ = tcsetattr(&input, OptionalActions::Now, &bare);
        }
        Self { input, before }
    }

    fn pressed(&self) -> bool {
        self.before.is_some() && self.input.lock().read(&mut [0; 64]).is_ok_and(|count| count > 0)
    }
}

impl Drop for Keys {
    fn drop(&mut self) {
        if let Some(before) = &self.before {
            _ = tcsetattr(&self.input, OptionalActions::Drain, before);
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    fn asked(line: &str) -> Result<Asked, String> {
        read(&line.split_whitespace().map(Into::into).collect::<Vec<_>>())
    }

    #[test]
    fn whats_asked_for() {
        let all = asked("--spin --loop --theme nord/dark --width 4 --seconds 1.5 -- --structure OS").unwrap();
        assert!(all.alone && all.on_and_on && !all.still);
        assert_eq!((all.theme.as_deref(), all.width, all.seconds), (Some("nord/dark"), NARROWEST, 1.5));
        assert_eq!(all.fastfetchs, ["--structure", "OS"]);
        for wrong in ["--nope", "--width", "--width wide", "--turns inf"] {
            assert!(asked(wrong).is_err(), "{wrong}");
        }
    }
}
