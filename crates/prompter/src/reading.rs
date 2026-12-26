//! How far the user has read, and when the text has to move again. It knows nothing about windows.

use std::time::Duration;

/// The slowest and the fastest speech, in words per minute.
pub const SPEED_LIMITS: (f64, f64) = (20.0, 600.0);
/// The text never moves more often than this.
const MIN_STEP_TIME: Duration = Duration::from_millis(16);
/// "Back" goes to the start of this part if the user has read at least this much of the whole text in it, in seconds.
/// Otherwise it goes to the part before.
const SECONDS_INTO_PART: f64 = 2.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum State {
    Paused,
    /// The seconds until it starts.
    CountingDown(f64),
    Running,
    Finished,
}

/// Where the lines and the parts begin, in pixels from the start of the text.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Layout {
    pub height: f64,
    pub line_starts: Vec<f64>,
    pub part_starts: Vec<f64>,
}

#[derive(Debug)]
pub struct Reader {
    pub state: State,
    pub words_per_minute: f64,
    word_count: f64,
    countdown: f64,
    /// Moves a whole line at a time.
    reduces_motion: bool,
    layout: Layout,
    /// How much has been read, from 0 to 1.
    progress: f64,
}

impl Reader {
    pub fn new(word_count: f64, words_per_minute: f64, countdown: f64, reduces_motion: bool) -> Self {
        Self {
            state: State::Paused,
            words_per_minute,
            word_count,
            countdown,
            reduces_motion,
            layout: Layout::default(),
            progress: 0.0,
        }
    }

    /// The text has another height, for example because it is shown on another screen. The place in the text stays.
    pub fn set_layout(&mut self, layout: Layout) {
        self.layout = layout;
    }

    pub fn toggle(&mut self) {
        self.state = match self.state {
            State::Running | State::CountingDown(_) => State::Paused,
            State::Paused | State::Finished if self.word_count <= 0.0 => State::Paused,
            State::Paused if self.progress > 0.0 => State::Running,
            State::Paused | State::Finished => {
                self.progress = 0.0;
                if self.countdown > 0.0 { State::CountingDown(self.countdown) } else { State::Running }
            }
        };
    }

    pub fn is_moving(&self) -> bool {
        matches!(self.state, State::Running | State::CountingDown(_))
    }

    pub fn restart(&mut self) {
        self.move_to(0.0);
    }

    pub fn change_speed(&mut self, words_per_minute: f64) {
        self.words_per_minute =
            (self.words_per_minute + words_per_minute).clamp(SPEED_LIMITS.0, SPEED_LIMITS.1);
    }

    pub fn move_by_line(&mut self, is_forward: bool) {
        // Half a pixel, so that a place at the very start of a line counts as that line.
        let place = self.place();
        let line_starts = &self.layout.line_starts;
        let new_place = if is_forward {
            line_starts.iter().copied().find(|start| *start > place + 0.5).unwrap_or(self.layout.height)
        } else {
            line_starts.iter().copied().rfind(|start| *start < place - 0.5).unwrap_or(0.0)
        };
        self.move_to(new_place);
    }

    pub fn move_by_part(&mut self, is_forward: bool) {
        let place = self.place();
        let part_starts = &self.layout.part_starts;
        let new_place = if is_forward {
            part_starts.iter().copied().find(|start| *start > place + 0.5).unwrap_or(self.layout.height)
        } else {
            let margin = self.pixels_per_second() * SECONDS_INTO_PART;
            part_starts.iter().copied().rfind(|start| *start < place - margin.max(0.5)).unwrap_or(0.0)
        };
        self.move_to(new_place);
    }

    /// Time has passed since the last call.
    pub fn advance(&mut self, elapsed: Duration) {
        let seconds = elapsed.as_secs_f64();
        match self.state {
            State::CountingDown(seconds_left) if seconds_left > seconds => {
                self.state = State::CountingDown(seconds_left - seconds);
            }
            State::CountingDown(_) => self.state = State::Running,
            State::Running if self.word_count > 0.0 => {
                self.progress += seconds * self.words_per_minute / 60.0 / self.word_count;
                if self.progress >= 1.0 {
                    (self.progress, self.state) = (1.0, State::Finished);
                }
            }
            _ => {}
        }
    }

    /// Returns how far down the text the line to read is, in whole pixels.
    pub fn shown_place(&self) -> f64 {
        let place = self.place();
        if self.reduces_motion {
            let line_start = self.layout.line_starts.iter().copied().rfind(|start| *start <= place + 0.5);
            return line_start.unwrap_or(0.0).floor();
        }
        // The rounding may leave the place a hair before the pixel that the timer waited for.
        (place + 0.001).floor()
    }

    /// Returns how long it takes until something on the screen changes. None if nothing does.
    pub fn time_to_next_step(&self) -> Option<Duration> {
        let seconds = match self.state {
            State::Paused | State::Finished => return None,
            State::CountingDown(seconds_left) => {
                let rest = seconds_left.fract();
                if rest > 0.0 { rest } else { 1.0 }
            }
            State::Running => {
                let place = self.place();
                let line_starts = self.layout.line_starts.iter().copied();
                let next_place = if self.reduces_motion {
                    line_starts.clone().find(|start| *start > place + 0.5).unwrap_or(self.layout.height)
                } else {
                    self.shown_place() + 1.0
                };
                (next_place - place) / self.pixels_per_second()
            }
        };
        // Before the text has been laid out there are no pixels to go by.
        let step_time = Duration::try_from_secs_f64(seconds).unwrap_or(MIN_STEP_TIME);
        Some(step_time.max(MIN_STEP_TIME))
    }

    pub fn seconds_left(&self) -> f64 {
        (1.0 - self.progress) * self.word_count / self.words_per_minute * 60.0
    }

    /// How far down the text the user has read, in pixels.
    fn place(&self) -> f64 {
        self.progress * self.layout.height
    }

    fn move_to(&mut self, place: f64) {
        self.progress =
            if self.layout.height > 0.0 { (place / self.layout.height).clamp(0.0, 1.0) } else { 0.0 };
        if self.progress >= 1.0 && self.word_count > 0.0 {
            self.state = State::Finished;
        } else if self.state == State::Finished {
            self.state = State::Paused;
        }
    }

    fn pixels_per_second(&self) -> f64 {
        self.layout.height * self.words_per_minute / 60.0 / self.word_count.max(1.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 120 words at 120 words a minute: one minute for 1200 pixels, which is 20 pixels a second.
    fn new_reader(countdown: f64, reduces_motion: bool) -> Reader {
        let mut reader = Reader::new(120.0, 120.0, countdown, reduces_motion);
        let line_starts = (0..20).map(|line| f64::from(line) * 60.0).collect();
        reader.set_layout(Layout { height: 1200.0, line_starts, part_starts: vec![0.0, 300.0, 900.0] });
        reader
    }

    /// Runs as the window does, only without waiting. Returns the time and the number of steps.
    fn run_to_the_end(reader: &mut Reader) -> (f64, usize) {
        let (mut seconds, mut step_count) = (0.0, 0);
        while let Some(step_time) = reader.time_to_next_step() {
            reader.advance(step_time);
            (seconds, step_count) = (seconds + step_time.as_secs_f64(), step_count + 1);
            assert!(step_count < 10_000, "it never ends: {reader:?}");
        }
        (seconds, step_count)
    }

    #[test]
    fn it_takes_as_long_as_the_words_do() {
        let mut reader = new_reader(3.0, false);
        assert_eq!((reader.time_to_next_step(), reader.seconds_left()), (None, 60.0));
        reader.toggle();
        let (seconds, step_count) = run_to_the_end(&mut reader);
        assert!((seconds - 63.0).abs() < 0.1, "{seconds}");
        // One step for each pixel, and no more.
        assert!((1200..1210).contains(&step_count), "{step_count}");
        assert_eq!((reader.state, reader.shown_place()), (State::Finished, 1200.0));
    }

    #[test]
    fn with_less_motion_it_moves_a_line_at_a_time() {
        let mut reader = new_reader(0.0, true);
        reader.toggle();
        reader.advance(Duration::from_secs(4));
        assert_eq!(reader.shown_place(), 60.0, "80 pixels are the second line");
        let (_, step_count) = run_to_the_end(&mut reader);
        assert!(step_count <= 20, "{step_count}");
    }

    #[test]
    fn it_pauses_and_goes_on_from_the_same_place() {
        let mut reader = new_reader(3.0, false);
        reader.toggle();
        assert_eq!(reader.state, State::CountingDown(3.0));
        reader.advance(Duration::from_secs(4));
        reader.advance(Duration::from_secs(10));
        reader.toggle();
        assert_eq!((reader.state, reader.shown_place()), (State::Paused, 200.0));
        reader.advance(Duration::from_secs(10));
        assert_eq!(reader.shown_place(), 200.0);
        reader.toggle();
        assert_eq!(reader.state, State::Running, "it doesn't count down in the middle of the text");
    }

    #[test]
    fn it_goes_by_line_and_by_part() {
        let mut reader = new_reader(0.0, false);
        reader.move_by_line(true);
        assert_eq!(reader.shown_place(), 60.0);
        reader.move_by_line(false);
        assert_eq!(reader.shown_place(), 0.0);
        let mut places = Vec::new();
        for is_forward in [true, true, false, true, true] {
            reader.move_by_part(is_forward);
            places.push(reader.shown_place());
        }
        assert_eq!(places, [300.0, 900.0, 300.0, 900.0, 1200.0]);
        // Back in the middle of a part goes to its start.
        reader.move_by_line(false);
        reader.move_by_part(false);
        assert_eq!(reader.shown_place(), 900.0);
    }

    #[test]
    fn the_end_is_not_the_end_after_going_back() {
        let mut reader = new_reader(0.0, false);
        reader.toggle();
        reader.advance(Duration::from_secs(100));
        assert_eq!(reader.state, State::Finished);
        reader.move_by_line(false);
        assert_eq!(reader.state, State::Paused);
        reader.toggle();
        assert_eq!((reader.state, reader.shown_place()), (State::Running, 1140.0));
    }

    #[test]
    fn the_speed_has_limits_and_keeps_the_place() {
        let mut reader = new_reader(0.0, false);
        reader.move_by_part(true);
        reader.change_speed(120.0);
        assert_eq!((reader.shown_place(), reader.seconds_left()), (300.0, 22.5));
        reader.change_speed(10_000.0);
        assert_eq!(reader.words_per_minute, SPEED_LIMITS.1);
    }

    #[test]
    fn an_empty_text_never_starts() {
        let mut reader = Reader::new(0.0, 130.0, 3.0, false);
        reader.toggle();
        assert_eq!((reader.state, reader.time_to_next_step()), (State::Paused, None));
    }

    /// The text can be started before GTK has laid it out.
    #[test]
    fn a_text_without_a_layout_doesnt_run_without_rest() {
        let mut reader = Reader::new(10.0, 130.0, 0.0, false);
        reader.toggle();
        assert!(reader.time_to_next_step() >= Some(MIN_STEP_TIME));
    }

    /// Tries every order of what can happen, for a text of three lines and two parts.
    #[test]
    fn it_has_finished_exactly_when_it_is_at_the_end() {
        type Event = (&'static str, fn(&mut Reader));
        let events: [Event; 10] = [
            ("toggle", Reader::toggle),
            ("restart", Reader::restart),
            ("line forward", |reader| reader.move_by_line(true)),
            ("line back", |reader| reader.move_by_line(false)),
            ("part forward", |reader| reader.move_by_part(true)),
            ("part back", |reader| reader.move_by_part(false)),
            ("a second", |reader| reader.advance(Duration::from_secs(1))),
            ("faster", |reader| reader.change_speed(60.0)),
            ("slower", |reader| reader.change_speed(-60.0)),
            ("another screen", |reader| {
                let scale = if reader.layout.height > 60.0 { 1.0 } else { 2.0 };
                reader.set_layout(layout_of_three_lines(scale));
            }),
        ];
        for (word_count, reduces_motion) in [(3.0, false), (3.0, true), (0.0, false)] {
            let event_numbers: Vec<usize> = (0..events.len()).collect();
            ostrobar_fuzz::explore(&event_numbers, |event_numbers| {
                let mut reader = Reader::new(word_count, 60.0, 2.0, reduces_motion);
                reader.set_layout(layout_of_three_lines(1.0));
                for number in event_numbers {
                    // The speed has few values here, so that there is an end to what can happen.
                    let speed_before = reader.words_per_minute;
                    events[*number].1(&mut reader);
                    if ![60.0, 120.0].contains(&reader.words_per_minute) {
                        reader.words_per_minute = speed_before;
                    }
                }
                let names: Vec<_> = event_numbers.iter().map(|number| events[*number].0).collect();
                let is_at_end = reader.progress >= 1.0;
                assert!((0.0..=1.0).contains(&reader.progress), "{names:?}: {reader:?}");
                assert_eq!(
                    reader.state == State::Finished,
                    is_at_end && word_count > 0.0,
                    "{names:?}: {reader:?}"
                );
                assert_eq!(reader.time_to_next_step().is_some(), reader.is_moving(), "{names:?}: {reader:?}");
                format!("{reader:?}")
            });
        }
    }

    fn layout_of_three_lines(scale: f64) -> Layout {
        let line_starts = [0.0, 20.0, 40.0].map(|start| start * scale).to_vec();
        Layout { height: 60.0 * scale, line_starts, part_starts: vec![0.0, 40.0 * scale] }
    }
}
