//! Only for tests. Gives a function lots of broken and strange input, to find what makes it crash or hang.
//! Use it for everything that reads what comes from outside, such as a mail.
//!
//! The input is the same each time, so a test that fails here fails everywhere. To look for more, let it run
//! longer, with new input: `OSTROBAR_FUZZ_SECONDS=600 cargo test --release fuzz`.

use std::{
    env, fs,
    io::{self, Write},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

/// How many inputs are tried when no time is given.
const TRIES: u32 = 2_000;
/// About how long the longest inputs are, in bytes.
const LONG: usize = 200_000;
/// A function that needs longer than this for one input would hang on a larger one. It is long, because the
/// tests may run on a slow computer without optimization.
const SLOW: Duration = Duration::from_secs(4);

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
    let attempt = |input: &[u8]| {
        fs::write(&file, input).expect("the input is saved");
        let began = Instant::now();
        check(input);
        assert!(began.elapsed() < SLOW, "too slow: {:?} for {}", began.elapsed(), file.display());
    };
    // Not with `eprintln`, because tests hide that, and show it only if the test ends by itself.
    _ = writeln!(io::stderr(), "If this fails, the input is in {}", file.display());
    // Many of the same show whether something nests too deeply, or reads the rest again for each of them.
    for word in words.iter().filter(|word| !word.is_empty()) {
        attempt(word.repeat(LONG / word.len()).as_bytes());
    }
    let seconds = env::var("OSTROBAR_FUZZ_SECONDS").ok().and_then(|seconds| seconds.parse().ok());
    let until = seconds.map(|seconds| Instant::now() + Duration::from_secs(seconds));
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(1, |now| now.as_nanos() as u64);
    let mut random = Random(if until.is_some() { now | 1 } else { 0x9E37_79B9_7F4A_7C15 });
    let mut tries = 0;
    while until.map_or(tries < TRIES, |until| Instant::now() < until) {
        attempt(&input(&mut random, examples, words));
        tries += 1;
    }
    println!("{name}: {tries} inputs");
    _ = fs::remove_file(&file);
}

/// Makes up an input.
fn input(random: &mut Random, examples: &[&str], words: &[&str]) -> Vec<u8> {
    let word = |random: &mut Random| random.one_of(words).unwrap_or_default().as_bytes().to_vec();
    if random.below(40) == 0 {
        // A few words many times, and something else at the end.
        let few: Vec<u8> = (0..=random.below(4)).flat_map(|_| word(random)).collect();
        return [few.repeat(LONG / few.len().max(1)), word(random)].concat();
    }
    if examples.is_empty() || random.below(3) == 0 {
        return (0..random.below(60)).flat_map(|_| word(random)).collect();
    }
    let mut input = random.one_of(examples).unwrap_or_default().as_bytes().to_vec();
    for _ in 0..=random.below(8) {
        let (from, to) = (random.below(input.len() + 1), random.below(input.len() + 1));
        let some = from.min(to)..from.max(to);
        match random.below(6) {
            0 => _ = input.drain(some),
            1 => input.truncate(some.end),
            2 if input.len() < LONG => {
                let again = input[some].to_vec();
                input.splice(from..from, again);
            }
            3 => {
                if let Some(byte) = input.get_mut(from) {
                    *byte = random.next() as u8;
                }
            }
            4 => _ = input.splice(some, word(random)),
            _ => {
                let new = word(random);
                input.splice(from..from, new);
            }
        }
    }
    input
}

/// Numbers that look random (xorshift).
struct Random(u64);

impl Random {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    /// Returns a number from 0 up to, but not including, `most`.
    fn below(&mut self, most: usize) -> usize {
        // The lowest bits are the least random.
        ((self.next() >> 16) as usize).checked_rem(most).unwrap_or(0)
    }

    fn one_of<'a>(&mut self, all: &[&'a str]) -> Option<&'a str> {
        all.get(self.below(all.len())).copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fault_that_needs_two_words_is_found() {
        let found = std::panic::catch_unwind(|| {
            fuzz("itself", &["one two three"], &["(", ")", "x"], |input| {
                assert!(!input.windows(2).any(|two| two == b")("));
            });
        });
        assert!(found.is_err());
        let file = env::temp_dir().join(format!("ostrobar-fuzz-itself-{}", std::process::id()));
        assert!(fs::read(&file).expect("the input is left").windows(2).any(|two| two == b")("));
        _ = fs::remove_file(file);
    }
}
