//! Only for tests. Gives a function lots of broken and strange input, to find what makes it crash or hang.
//! Use it for everything that reads what comes from outside, such as a mail.
//!
//! The input is the same each time, so a test that fails here fails everywhere. To look for more, let it run
//! longer, with new input: `OSTROBAR_FUZZ_SECONDS=600 cargo test --release fuzz`.

mod private_bus;

pub use private_bus::PrivateBus;
use std::{
    collections::{BTreeMap, btree_map::Entry},
    env, fs,
    io::{self, Write},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

/// How many inputs are tried when no time is given.
const DEFAULT_TRIES: u32 = 2_000;
/// About how long the longest inputs are, in bytes.
const LONG_INPUT_BYTES: usize = 200_000;
/// A function that needs longer than this for one input would hang on a larger one. It is long, because the
/// tests may run on a slow computer without optimization.
const INPUT_TIME_LIMIT: Duration = Duration::from_secs(4);

/// Calls `check` with many inputs. `examples` are whole, valid inputs, which are damaged in different ways.
/// `words` are the pieces that have a meaning, which are put together at random, and also repeated many times.
///
/// Each input is saved in a file before it is tried, and the file is left there if the test fails.
///
/// # Panics
///
/// If `check` panics or is too slow, because that is what the test looks for.
pub fn fuzz(name: &str, examples: &[&str], words: &[&str], check: impl Fn(&[u8])) {
    let file = env::temp_dir().join(format!("ostrobar-fuzz-{name}-{}", std::process::id()));
    let check_input = |input: &[u8]| {
        fs::write(&file, input).expect("the input is saved");
        let started_at = Instant::now();
        check(input);
        assert!(
            started_at.elapsed() < INPUT_TIME_LIMIT,
            "too slow: {:?} for {}",
            started_at.elapsed(),
            file.display()
        );
    };
    // Not with `eprintln`, because tests hide that, and show it only if the test ends by itself.
    _ = writeln!(io::stderr(), "If this fails, the input is in {}", file.display());
    // Many of the same show whether something nests too deeply, or reads the rest again for each of them.
    for word in words.iter().filter(|word| !word.is_empty()) {
        check_input(word.repeat(LONG_INPUT_BYTES / word.len()).as_bytes());
    }
    let seconds = env::var("OSTROBAR_FUZZ_SECONDS").ok().and_then(|seconds| seconds.parse().ok());
    let deadline = seconds.map(|seconds| Instant::now() + Duration::from_secs(seconds));
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(1, |now| now.as_nanos() as u64);
    let mut random = Random(if deadline.is_some() { now | 1 } else { 0x9E37_79B9_7F4A_7C15 });
    let mut tried_count = 0;
    while deadline.map_or(tried_count < DEFAULT_TRIES, |until| Instant::now() < until) {
        check_input(&make_input(&mut random, examples, words));
        tried_count += 1;
    }
    println!("{name}: {tried_count} inputs");
    _ = fs::remove_file(&file);
}

/// How many states [`explore`] finds before it gives up. A state that counts something would never end.
const MAX_STATES: usize = 20_000;

/// Finds every state that events can lead to, by trying each event in each state that it finds. Returns the states,
/// each with one of the shortest ways there.
///
/// `run` starts from the beginning, lets the events happen in order, and returns the state. If the state has everything
/// that decides what happens next, the result is a proof: a state that isn't there can't be reached with these events.
///
/// # Panics
///
/// If there are too many states.
pub fn explore<Event: Copy, State: Ord + Clone>(
    events: &[Event],
    run: impl Fn(&[Event]) -> State,
) -> BTreeMap<State, Vec<Event>> {
    let mut ways = BTreeMap::from([(run(&[]), Vec::new())]);
    let mut untried: Vec<Vec<Event>> = vec![Vec::new()];
    while !untried.is_empty() {
        for way in std::mem::take(&mut untried) {
            for event in events {
                let longer_way = [way.as_slice(), &[*event]].concat();
                let state = run(&longer_way);
                if let Entry::Vacant(entry) = ways.entry(state) {
                    entry.insert(longer_way.clone());
                    untried.push(longer_way);
                }
            }
        }
        assert!(ways.len() < MAX_STATES, "more than {MAX_STATES} states");
    }
    ways
}

/// Makes up an input.
fn make_input(random: &mut Random, examples: &[&str], words: &[&str]) -> Vec<u8> {
    let random_word = |random: &mut Random| random.pick(words).unwrap_or_default().as_bytes().to_vec();
    if random.number_below(40) == 0 {
        // A few words many times, and something else at the end.
        let few_words: Vec<u8> = (0..=random.number_below(4)).flat_map(|_| random_word(random)).collect();
        return [few_words.repeat(LONG_INPUT_BYTES / few_words.len().max(1)), random_word(random)].concat();
    }
    if examples.is_empty() || random.number_below(3) == 0 {
        return (0..random.number_below(60)).flat_map(|_| random_word(random)).collect();
    }
    let mut input = random.pick(examples).unwrap_or_default().as_bytes().to_vec();
    for _ in 0..=random.number_below(8) {
        let (first_index, second_index) =
            (random.number_below(input.len() + 1), random.number_below(input.len() + 1));
        let range = first_index.min(second_index)..first_index.max(second_index);
        match random.number_below(6) {
            0 => _ = input.drain(range),
            1 => input.truncate(range.end),
            2 if input.len() < LONG_INPUT_BYTES => {
                let repeated = input[range].to_vec();
                input.splice(first_index..first_index, repeated);
            }
            3 => {
                if let Some(byte) = input.get_mut(first_index) {
                    *byte = random.next_number() as u8;
                }
            }
            4 => _ = input.splice(range, random_word(random)),
            _ => {
                let new_word = random_word(random);
                input.splice(first_index..first_index, new_word);
            }
        }
    }
    input
}

/// Numbers that look random (xorshift).
struct Random(u64);

impl Random {
    fn next_number(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    /// Returns a number from 0 up to, but not including, `limit`.
    fn number_below(&mut self, limit: usize) -> usize {
        // The lowest bits are the least random.
        ((self.next_number() >> 16) as usize).checked_rem(limit).unwrap_or(0)
    }

    fn pick<'a>(&mut self, choices: &[&'a str]) -> Option<&'a str> {
        choices.get(self.number_below(choices.len())).copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_state_is_found_with_a_shortest_way_there() {
        // A counter that stops at 3, and that can only be emptied when it is full.
        let run = |events: &[char]| {
            events.iter().fold(0, |count, event| match event {
                '+' => (count + 1).min(3),
                _ if count == 3 => 0,
                _ => count,
            })
        };
        let ways = explore(&['+', '0'], run);
        assert_eq!(ways.keys().copied().collect::<Vec<_>>(), [0, 1, 2, 3]);
        assert_eq!(ways[&2], ['+', '+']);
    }

    #[test]
    fn a_fault_that_needs_two_words_is_found() {
        let result = std::panic::catch_unwind(|| {
            fuzz("itself", &["one two three"], &["(", ")", "x"], |input| {
                assert!(!input.windows(2).any(|pair| pair == b")("));
            });
        });
        assert!(result.is_err());
        let file = env::temp_dir().join(format!("ostrobar-fuzz-itself-{}", std::process::id()));
        assert!(fs::read(&file).expect("the input is left").windows(2).any(|pair| pair == b")("));
        _ = fs::remove_file(file);
    }
}
