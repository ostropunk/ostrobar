//! `ostrobar fetch`: runs fastfetch with the bar's pill as its logo. The pill rolls for a moment and then
//! stops.

use crate::{
    desk::write_if_changed,
    logo::{self, COLUMNS_BESIDE, LINES_ABOVE, LogoPill, RESTING_ROLL},
    theme_request::ThemeRequest,
};
use ostrobar_core::{
    folders::Folders,
    loaded_settings::LoadedSettings,
    programs::{is_installed, quote_for_shell},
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
const FRAMES_PER_SECOND: f64 = 30.0;
const MIN_WIDTH: usize = 16;

#[derive(Debug, PartialEq)]
struct FetchOptions {
    theme: Option<String>,
    width: usize,
    turns: f64,
    seconds: f64,
    tilt: f64,
    yaw: f64,
    /// `--loop`
    is_endless: bool,
    /// `--print`
    is_still: bool,
    /// `--spin`
    is_pill_only: bool,
    /// The options for fastfetch, which come after `--`.
    fastfetch_arguments: Vec<String>,
}

/// Where the pill is on the screen: how many lines above the cursor it starts, and at which column.
#[derive(Clone, Copy)]
struct ScreenPosition {
    lines_up: usize,
    column: usize,
}

pub fn run(arguments: &[String]) -> Result<(), String> {
    if arguments.iter().any(|argument| argument == "--help" || argument == "-h") {
        println!("{HELP}");
        return Ok(());
    }
    let options = parse_options(arguments)?;
    let folders = Folders::of_this_program()?;
    let text_picture = logo::read_text_picture(&folders.theme_templates_folder())?;
    let theme_request = theme_request(folders.clone(), options.theme.as_deref())?;
    let pill = LogoPill::new(&text_picture, &theme_request, options.width, (options.tilt, options.yaw))?;
    let still_lines = pill.frame(RESTING_ROLL);
    if options.is_still || options.is_pill_only {
        println!("{}", still_lines.join("\n"));
        let position = ScreenPosition { lines_up: still_lines.len(), column: 0 };
        match (options.is_still, options.is_endless) {
            (true, _) => eprintln!("\"width\": {}, \"height\": {}", options.width, still_lines.len()),
            (_, true) => roll_until_key(&pill, &options, position),
            _ => roll_to_a_stop(&pill, &options, position),
        }
        return Ok(());
    }
    if !is_installed("fastfetch") {
        println!("{}", still_lines.join("\n"));
        return Err("fastfetch isn't installed (sudo pacman -S fastfetch): the pill alone".into());
    }
    let logo_file = folders.state.join("fetch-logo.txt");
    write_if_changed(&logo_file, &(still_lines.join("\n") + "\n"))?;
    let command = fastfetch_command(&logo_file.display().to_string(), &options, still_lines.len());
    if options.is_endless {
        roll_above_fastfetch(&pill, &options, &command, &still_lines)
    } else {
        roll_before_fastfetch(&pill, &options, &command, &still_lines)
    }
}

fn parse_options(arguments: &[String]) -> Result<FetchOptions, String> {
    let (own_arguments, fastfetch_arguments) = match arguments.iter().position(|argument| argument == "--") {
        Some(separator_index) => (&arguments[..separator_index], arguments[separator_index + 1..].to_vec()),
        None => (arguments, Vec::new()),
    };
    let mut options = FetchOptions {
        theme: None,
        width: logo::DEFAULT_WIDTH,
        turns: 1.0,
        seconds: 2.4,
        tilt: logo::DEFAULT_POSE.0,
        yaw: logo::DEFAULT_POSE.1,
        is_endless: false,
        is_still: false,
        is_pill_only: false,
        fastfetch_arguments,
    };
    let mut remaining = own_arguments.iter();
    while let Some(argument) = remaining.next() {
        let mut next_value = || remaining.next().ok_or_else(|| format!("{argument}: of what?"));
        let number = |text: &String| {
            let number = text.parse::<f64>().ok().filter(|n| n.is_finite());
            number.ok_or_else(|| format!("{argument}: \"{text}\" isn't a number"))
        };
        match argument.as_str() {
            "--loop" => options.is_endless = true,
            "--print" => options.is_still = true,
            "--spin" => options.is_pill_only = true,
            "--theme" => options.theme = Some(next_value()?.clone()),
            "--width" => options.width = (number(next_value()?)? as usize).clamp(MIN_WIDTH, 500),
            "--turns" => options.turns = number(next_value()?)?,
            "--seconds" => options.seconds = number(next_value()?)?.clamp(0.0, 3600.0),
            "--tilt" => options.tilt = number(next_value()?)?,
            "--yaw" => options.yaw = number(next_value()?)?,
            _ => return Err(format!("no \"{argument}\" (ostrobar fetch --help)")),
        }
    }
    Ok(options)
}

/// Returns the colours of a theme, or of the bar's current theme if none is given.
fn theme_request(folders: Folders, theme_name: Option<&str>) -> Result<ThemeRequest, String> {
    let mut loaded_settings = LoadedSettings::read(folders);
    if let Some(theme_name) = theme_name {
        loaded_settings.choose_theme_for_now(theme_name)?;
    }
    serde_json::from_value(loaded_settings.theme_for_apps(None)).map_err(|e| e.to_string())
}

fn fastfetch_command(logo_path: &str, options: &FetchOptions, line_count: usize) -> Vec<String> {
    let (width, line_count) = (options.width.to_string(), line_count.to_string());
    let (lines_above, columns_beside) = (LINES_ABOVE.to_string(), COLUMNS_BESIDE.to_string());
    let own_options = [
        ["--logo-type", "file-raw"],
        ["--logo", logo_path],
        ["--logo-width", &width],
        ["--logo-height", &line_count],
        ["--logo-padding-top", &lines_above],
        ["--logo-padding-left", &columns_beside],
    ];
    let own_arguments = own_options.iter().flatten().map(|argument| (*argument).to_owned());
    ["fastfetch".to_owned()]
        .into_iter()
        .chain(own_arguments)
        .chain(options.fastfetch_arguments.iter().cloned())
        .collect()
}

/// Lets the pill roll first, and then writes fastfetch's output over it. fastfetch replaces this program, so
/// that it finds the user's own shell when it looks for the program that started it.
fn roll_before_fastfetch(
    pill: &LogoPill,
    options: &FetchOptions,
    command: &[String],
    still_lines: &[String],
) -> Result<(), String> {
    if options.seconds > 0.0
        && terminal_rows().is_some_and(|row_count| still_lines.len() + LINES_ABOVE < row_count)
    {
        let indent = " ".repeat(COLUMNS_BESIDE);
        let indented_lines: String = still_lines.iter().map(|line| format!("{indent}{line}\n")).collect();
        print!("{}{indented_lines}", "\n".repeat(LINES_ABOVE));
        roll_to_a_stop(pill, options, ScreenPosition { lines_up: still_lines.len(), column: COLUMNS_BESIDE });
        print!("\x1b[{}A\r", still_lines.len() + LINES_ABOVE);
        _ = io::stdout().flush();
    }
    let error = Command::new(&command[0]).args(&command[1..]).exec();
    Err(format!("fastfetch can't be started: {error}"))
}

/// Runs fastfetch first, and then lets the pill roll on top of what it wrote. fastfetch is started by a
/// shell, so that it reports the user's shell here too.
fn roll_above_fastfetch(
    pill: &LogoPill,
    options: &FetchOptions,
    command: &[String],
    still_lines: &[String],
) -> Result<(), String> {
    let shell = env::var("SHELL").ok().filter(|shell| !shell.is_empty()).unwrap_or_else(|| "/bin/sh".into());
    let quoted_arguments: Vec<_> = command.iter().map(|argument| quote_for_shell(argument)).collect();
    // The extra command at the end is needed, because a shell that only runs one command is replaced by that
    // command.
    let command_line = format!("{} --pipe false; true", quoted_arguments.join(" "));
    let output = Command::new(shell).args(["-c", &command_line]).stderr(Stdio::inherit()).output();
    let output = output.map_err(|e| format!("fastfetch can't be started: {e}"))?;
    let output = String::from_utf8_lossy(&output.stdout);
    let output = output.trim_end_matches('\n');
    println!("{output}");
    let line_count = output.lines().count();
    if terminal_rows()
        .is_some_and(|row_count| line_count < row_count && still_lines.len() + LINES_ABOVE < row_count)
    {
        roll_until_key(
            pill,
            options,
            ScreenPosition { lines_up: line_count.saturating_sub(LINES_ABOVE), column: COLUMNS_BESIDE },
        );
    }
    Ok(())
}

/// Returns the height of the terminal in lines, or None if the output isn't a terminal.
fn terminal_rows() -> Option<usize> {
    let stdout = io::stdout();
    stdout.is_terminal().then(|| tcgetwinsize(&stdout).ok()).flatten().map(|size| usize::from(size.ws_row))
}

/// Rolls the pill, quickly at first and then slower until it stops.
fn roll_to_a_stop(pill: &LogoPill, options: &FetchOptions, position: ScreenPosition) {
    let last_frame = (options.seconds * FRAMES_PER_SECOND).max(2.0) as u32;
    for frame_number in 0..=last_frame {
        let remaining = (1.0 - f64::from(frame_number) / f64::from(last_frame)).powi(3);
        show_frame(|| draw_lines(&pill.frame(RESTING_ROLL - options.turns * 2.0 * PI * remaining), position));
    }
}

/// Rolls the pill until a key is pressed, and then on until its front is visible. The pill looks the same
/// after every half turn, so each frame of a half turn is only made once.
fn roll_until_key(pill: &LogoPill, options: &FetchOptions, position: ScreenPosition) {
    let key_reader = KeyReader::new();
    let frame_count = (options.seconds * FRAMES_PER_SECOND).max(8.0) as usize;
    let mut frames: Vec<Vec<String>> = Vec::new();
    let mut is_stopping = false;
    for frame_index in (0..frame_count).cycle() {
        if frame_index == 0 && is_stopping {
            break;
        }
        if frames.len() == frame_index {
            frames.push(pill.frame(RESTING_ROLL - PI + PI * frame_index as f64 / frame_count as f64));
        }
        show_frame(|| draw_lines(&frames[frame_index], position));
        is_stopping |= key_reader.take_key_press();
    }
    draw_lines(&pill.frame(RESTING_ROLL), position);
}

fn show_frame(show: impl FnOnce()) {
    let started_at = Instant::now();
    show();
    thread::sleep(Duration::from_secs_f64(1.0 / FRAMES_PER_SECOND).saturating_sub(started_at.elapsed()));
}

/// Draws all lines at once in their place. The cursor stays where it was.
fn draw_lines(lines: &[String], position: ScreenPosition) {
    let indent = if position.column > 0 { format!("\x1b[{}C", position.column) } else { String::new() };
    let text: String = lines.iter().map(|line| format!("\r{indent}{line}\x1b[1B")).collect();
    print!("\x1b[?2026h\x1b7\x1b[{}A{text}\x1b8\x1b[?2026l", position.lines_up);
    _ = io::stdout().flush();
}

/// Reads key presses without waiting for Enter and without showing them. Ctrl+C also counts as a key press.
/// The terminal gets its earlier settings back when this is dropped.
struct KeyReader {
    input: Stdin,
    saved_settings: Option<Termios>,
}

impl KeyReader {
    fn new() -> Self {
        let input = io::stdin();
        let saved_settings = tcgetattr(&input).ok();
        if let Some(mut raw_settings) = saved_settings.clone() {
            raw_settings.local_modes.remove(LocalModes::ICANON | LocalModes::ECHO | LocalModes::ISIG);
            // A read returns at once, even if no key has been pressed.
            raw_settings.special_codes[SpecialCodeIndex::VMIN] = 0;
            raw_settings.special_codes[SpecialCodeIndex::VTIME] = 0;
            _ = tcsetattr(&input, OptionalActions::Now, &raw_settings);
        }
        Self { input, saved_settings }
    }

    fn take_key_press(&self) -> bool {
        self.saved_settings.is_some()
            && self.input.lock().read(&mut [0; 64]).is_ok_and(|byte_count| byte_count > 0)
    }
}

impl Drop for KeyReader {
    fn drop(&mut self) {
        if let Some(saved_settings) = &self.saved_settings {
            _ = tcsetattr(&self.input, OptionalActions::Drain, saved_settings);
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    fn parse_line(line: &str) -> Result<FetchOptions, String> {
        parse_options(&line.split_whitespace().map(Into::into).collect::<Vec<_>>())
    }

    #[test]
    fn options_are_read() {
        let options =
            parse_line("--spin --loop --theme nord/dark --width 4 --seconds 1.5 -- --structure OS").unwrap();
        assert!(options.is_pill_only && options.is_endless && !options.is_still);
        assert_eq!(
            (options.theme.as_deref(), options.width, options.seconds),
            (Some("nord/dark"), MIN_WIDTH, 1.5)
        );
        assert_eq!(options.fastfetch_arguments, ["--structure", "OS"]);
        for bad_line in ["--nope", "--width", "--width wide", "--turns inf"] {
            assert!(parse_line(bad_line).is_err(), "{bad_line}");
        }
    }
}
