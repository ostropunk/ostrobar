//! When the password may be sent. Many servers lock an account after too many wrong passwords, so all connections of
//! the account share one count of the logins that failed, and the pauses after them.

use crate::connection::ConnectionProblem;
use rustix::time::{ClockId, clock_gettime};
use std::{
    collections::VecDeque,
    sync::{Condvar, Mutex, MutexGuard, PoisonError},
    thread,
    time::Duration,
};

/// How long to wait before connecting again after the connection was lost. The first pause after a failed login is
/// twice as long, and each one after that is twice as long as the one before.
pub const RECONNECT_DELAY: Duration = Duration::from_secs(30);
/// The longest pause, counted in [`RECONNECT_DELAY`]s: an hour.
const MAX_PAUSE_FACTOR: u32 = 120;
/// How many times in a row the pill sends a password by itself that the server refuses. It takes about two hours.
pub const MAX_REFUSED_LOGINS: u32 = 8;
/// The pill never logs in by itself more often than this, whatever the reason is. It is a last safety net, because a
/// provider may lock an account that logs in all the time, even with the right password.
const MAX_LOGINS_PER_HOUR: usize = 60;
/// How many logins there may be in one [`RECONNECT_DELAY`] before the pill waits by itself. The account has two
/// connections, and neither has to wait for the other: not at the start, and not when both have been lost and the user
/// opens a mail.
const MAX_LOGINS_PER_DELAY: usize = 3;
const TOO_MANY_LOGINS: &str = "too many logins in an hour";
/// How often a waiting thread looks at the clock. A wait doesn't count the time that the computer is asleep, but a
/// pause does.
const CLOCK_CHECK_INTERVAL: Duration = Duration::from_secs(60);

/// Returns how long the computer has been on, with the time that it was asleep, in milliseconds. The pauses are counted
/// with this and not with the time of day, which can be set back.
pub fn uptime_ms() -> i64 {
    let uptime = clock_gettime(ClockId::Boottime);
    uptime.tv_sec * 1000 + uptime.tv_nsec / 1_000_000
}

/// The account's password, and how the logins with it have gone.
#[derive(Debug)]
pub struct Login {
    /// Held during a login, so that two connections never try the same password at once.
    attempt: Mutex<()>,
    state: Mutex<LoginState>,
    has_changed: Condvar,
    reconnect_delay: Duration,
}

#[derive(Debug, Default)]
struct LoginState {
    password: Option<String>,
    /// How many times in a row the password was sent without being accepted.
    failed_logins: u32,
    /// How many of those times the server said that the password is wrong.
    refused_logins: u32,
    /// Whether the last password that the server saw is wrong for certain. It isn't sent again until the user asks for
    /// it. If `refused_logins` is 0, `password` is a newer one that the server hasn't seen.
    has_given_up: bool,
    /// What the server said last.
    problem: String,
    /// When the last login failed, as [`uptime_ms`] counts.
    failed_at: i64,
    /// The password isn't sent before this.
    next_try_at: i64,
    /// When something that happened last ended a pause early.
    pause_ended_at: Option<i64>,
    /// How many times something has happened that makes it worth trying at once.
    interruptions: u64,
    /// When the password was sent the last times, at most [`MAX_LOGINS_PER_HOUR`] of them.
    login_times: VecDeque<i64>,
}

/// Who wants to log in, before the pill has connected or after it has given up.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoginReason {
    ByItself,
    UserAsked,
}

impl Default for Login {
    fn default() -> Self {
        Self::with_reconnect_delay(RECONNECT_DELAY)
    }
}

impl Login {
    pub fn with_reconnect_delay(reconnect_delay: Duration) -> Self {
        Self {
            attempt: Mutex::default(),
            state: Mutex::default(),
            has_changed: Condvar::new(),
            reconnect_delay,
        }
    }

    fn lock_state(&self) -> MutexGuard<'_, LoginState> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Returns the password, unless the server has refused it.
    pub fn usable_password(&self) -> Option<String> {
        let state = self.lock_state();
        state.password.clone().filter(|_| !state.has_given_up)
    }

    /// Returns the password for the server that sends mail. If the other server has just refused it, it isn't sent
    /// there either.
    pub fn password_for_sending(&self) -> Result<String, ConnectionProblem> {
        let state = self.lock_state();
        if state.refused_logins > 0 {
            return Err(ConnectionProblem::LoginPaused(state.problem.clone()));
        }
        state.password.clone().ok_or(ConnectionProblem::KEYRING_IS_LOCKED)
    }

    /// Whether the last login failed, or the pill has to wait because it has logged in too often.
    pub fn has_problem(&self) -> bool {
        let state = self.lock_state();
        state.password.is_none() || state.failed_logins > 0 || self.ms_until_hour_has_room(&state) > 0
    }

    /// Returns when the password may be sent again, as [`uptime_ms`] counts.
    pub fn next_try_at(&self) -> i64 {
        let state = self.lock_state();
        state.next_try_at.max(uptime_ms() + self.ms_until_hour_has_room(&state))
    }

    /// Makes a new connection with the password that is known. If there is a pause, nothing is sent.
    pub fn log_in<T>(
        &self,
        connect: impl FnOnce(&str) -> Result<T, ConnectionProblem>,
    ) -> Result<T, ConnectionProblem> {
        let choose_password = |state: &mut LoginState| {
            let password = state.password.clone().ok_or(ConnectionProblem::KEYRING_IS_LOCKED)?;
            if state.has_given_up || state.pause_left() > 0 {
                return Err(ConnectionProblem::LoginPaused(state.problem.clone()));
            }
            Ok(password)
        };
        self.connect_and_count(choose_password, LoginReason::ByItself, MAX_REFUSED_LOGINS, connect)
    }

    /// Logs in with a password that may be a new one. If the server refuses it, it isn't sent again by itself. Only a
    /// user who asks ends a pause.
    pub fn log_in_with<T>(
        &self,
        password: &str,
        reason: LoginReason,
        connect: impl FnOnce(&str) -> Result<T, ConnectionProblem>,
    ) -> Result<T, ConnectionProblem> {
        let choose_password = |state: &mut LoginState| {
            if reason == LoginReason::ByItself {
                let is_known = state.password.as_deref() == Some(password);
                if state.has_given_up && is_known && state.refused_logins > 0 {
                    return Err(ConnectionProblem::LoginGivenUp(state.problem.clone()));
                }
                if state.pause_left() > 0 {
                    return Err(ConnectionProblem::LoginPaused(state.problem.clone()));
                }
            }
            if state.password.as_deref() != Some(password) {
                (state.password, state.refused_logins) = (Some(password.to_owned()), 0);
                if state.has_given_up {
                    // The pause was for the old password.
                    state.next_try_at = 0;
                }
            }
            Ok(password.to_owned())
        };
        self.connect_and_count(choose_password, reason, 1, connect)
    }

    /// Connects, and counts how it went. When the server has refused the password `max_refused_logins` times in a row, the
    /// pill gives up. All logins to the server that has the mail are made here. `choose_password` says whether a password
    /// may be sent now, and which.
    fn connect_and_count<T>(
        &self,
        choose_password: impl Fn(&mut LoginState) -> Result<String, ConnectionProblem>,
        reason: LoginReason,
        max_refused_logins: u32,
        connect: impl FnOnce(&str) -> Result<T, ConnectionProblem>,
    ) -> Result<T, ConnectionProblem> {
        let (_attempt, password) = loop {
            let attempt = self.attempt.lock().unwrap_or_else(PoisonError::into_inner);
            let password = choose_password(&mut self.lock_state())?;
            let time_until_room = match reason {
                LoginReason::ByItself => self.time_until_room()?,
                LoginReason::UserAsked => Duration::ZERO,
            };
            if time_until_room.is_zero() {
                break (attempt, password);
            }
            // The other connection can log in meanwhile, if the user asks for it.
            drop(attempt);
            thread::sleep(time_until_room);
        };
        let result = connect(&password);
        let mut state = self.lock_state();
        if matches!(
            result,
            Ok(_) | Err(ConnectionProblem::LoginRefused(_) | ConnectionProblem::LoginUndecided(_))
        ) {
            if state.login_times.len() == MAX_LOGINS_PER_HOUR {
                state.login_times.pop_front();
            }
            state.login_times.push_back(uptime_ms());
        }
        let is_refused = match &result {
            Ok(_) => {
                state.note_success();
                self.has_changed.notify_all();
                return result;
            }
            Err(ConnectionProblem::LoginRefused(_)) => true,
            Err(ConnectionProblem::LoginUndecided(_)) => false,
            // The password wasn't sent.
            Err(_) => return result,
        };
        state.failed_logins += 1;
        state.refused_logins += u32::from(is_refused);
        state.has_given_up = is_refused && state.refused_logins >= max_refused_logins;
        state.failed_at = uptime_ms();
        state.next_try_at = state.failed_at + ms(self.pause_after(state.failed_logins));
        self.has_changed.notify_all();
        result.map_err(|problem| {
            state.problem = problem.to_string();
            if state.has_given_up { ConnectionProblem::LoginGivenUp(state.problem.clone()) } else { problem }
        })
    }

    /// Returns how long the pill has to wait because it has just logged in several times. If there have been too many
    /// logins in an hour, it returns a problem instead, as that wait can be long.
    fn time_until_room(&self) -> Result<Duration, ConnectionProblem> {
        let state = self.lock_state();
        let hour_left = self.ms_until_hour_has_room(&state);
        if hour_left > 0 {
            let minutes = (hour_left + 59_999) / 60_000;
            eprintln!("{MAX_LOGINS_PER_HOUR} logins in an hour: the next one waits for {minutes} min");
            return Err(ConnectionProblem::LoginPaused(TOO_MANY_LOGINS.into()));
        }
        let earlier_login_at = state.login_times.iter().rev().nth(MAX_LOGINS_PER_DELAY - 1);
        let ms_left =
            earlier_login_at.map_or(0, |login_at| login_at + ms(self.reconnect_delay) - uptime_ms());
        Ok(Duration::from_millis(u64::try_from(ms_left).unwrap_or(0)))
    }

    /// Returns how long it is until there have been fewer than [`MAX_LOGINS_PER_HOUR`] in an hour, in milliseconds.
    fn ms_until_hour_has_room(&self, state: &LoginState) -> i64 {
        // The longest pause is an hour.
        let hour = self.max_pause_ms();
        let oldest_login_at =
            state.login_times.front().filter(|_| state.login_times.len() == MAX_LOGINS_PER_HOUR);
        oldest_login_at.map_or(0, |oldest_login_at| (oldest_login_at + hour - uptime_ms()).max(0))
    }

    fn pause_after(&self, failed_logins: u32) -> Duration {
        self.reconnect_delay * 2u32.saturating_pow(failed_logins).min(MAX_PAUSE_FACTOR)
    }

    fn max_pause_ms(&self) -> i64 {
        ms(self.reconnect_delay * MAX_PAUSE_FACTOR)
    }

    /// Returns a number for [`Self::wait_for_next_try`]. Ask for it before trying.
    pub fn interruption_count(&self) -> u64 {
        self.lock_state().interruptions
    }

    /// Ends the pauses, because the network is back, the computer has woken up, or the user wants it. A network can come
    /// and go many times. So a password that has just failed still isn't sent at once, and a pause after a failed login
    /// ends early at most once in an hour.
    pub fn end_pause(&self) {
        let mut state = self.lock_state();
        let early_try_at = state.failed_at + ms(self.reconnect_delay);
        // The longest pause is an hour.
        let may_end =
            state.pause_ended_at.is_none_or(|ended_at| uptime_ms() - ended_at >= self.max_pause_ms());
        if early_try_at < state.next_try_at && may_end {
            (state.next_try_at, state.pause_ended_at) = (early_try_at, Some(uptime_ms()));
        }
        state.interruptions += 1;
        self.has_changed.notify_all();
    }

    /// Waits after a failed try until it is time for the next one. After the pill has given up, that is when a login
    /// that the user has asked for has worked. It also ends when the other connection has failed to log in, so that the
    /// caller hears about that. `interruptions_before` is what [`Self::interruption_count`] was before the
    /// failed try.
    pub fn wait_for_next_try(&self, interruptions_before: u64) {
        let reconnect_at = uptime_ms() + ms(self.reconnect_delay);
        let mut state = self.lock_state();
        let failed_logins_before = state.failed_logins;
        loop {
            let has_been_interrupted = state.interruptions != interruptions_before;
            if state.has_given_up {
                state = self.has_changed.wait(state).unwrap_or_else(PoisonError::into_inner);
                continue;
            }
            let mut ms_left = state.pause_left();
            if !has_been_interrupted {
                ms_left = ms_left.max(reconnect_at - uptime_ms()).max(self.ms_until_hour_has_room(&state));
            }
            let time_left = Duration::from_millis(u64::try_from(ms_left).unwrap_or(0));
            if time_left.is_zero() || state.failed_logins > failed_logins_before {
                return;
            }
            let result = self.has_changed.wait_timeout(state, time_left.min(CLOCK_CHECK_INTERVAL));
            state = result.unwrap_or_else(PoisonError::into_inner).0;
        }
    }
}

impl LoginState {
    fn note_success(&mut self) {
        // The other connection may be waiting. Without a failed login it isn't, and then this mustn't count: the
        // connection that has just logged in may be lost at once, and has to wait before it tries again.
        self.interruptions += u64::from(self.failed_logins > 0);
        (self.failed_logins, self.refused_logins, self.has_given_up) = (0, 0, false);
        self.next_try_at = 0;
        self.problem.clear();
    }

    /// Returns how much of the pause is left, in milliseconds.
    fn pause_left(&self) -> i64 {
        (self.next_try_at - uptime_ms()).max(0)
    }
}

fn ms(duration: Duration) -> i64 {
    i64::try_from(duration.as_millis()).unwrap_or(i64::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn minutes(login: &Login) -> i64 {
        (login.next_try_at() - uptime_ms() + 30_000) / 60_000
    }

    #[test]
    fn the_pauses_after_failed_logins_grow_to_an_hour() {
        let undecided = || Err::<(), _>(ConnectionProblem::LoginUndecided("too busy".into()));
        let refused = || Err::<(), _>(ConnectionProblem::LoginRefused("wrong password".into()));
        let login = Login::default();
        let pauses = [(); 9].map(|()| {
            login.log_in_with("made up", LoginReason::UserAsked, |_| undecided()).expect_err("too busy");
            let paused = login.log_in(|_| -> Result<(), _> { panic!("the password is sent in a pause") });
            assert!(matches!(paused, Err(ConnectionProblem::LoginPaused(text)) if text == "too busy"));
            minutes(&login)
        });
        assert_eq!(pauses, [1, 2, 4, 8, 16, 32, 60, 60, 60]);

        login.log_in_with("made up", LoginReason::UserAsked, |_| Ok(())).expect("logged in");
        assert!(!login.has_problem());
        login.lock_state().login_times.clear();
        login.log_in(|_| refused()).expect_err("refused");
        assert_eq!(minutes(&login), 1, "a login that works ends the long pauses");
    }

    #[test]
    fn the_pill_never_logs_in_more_than_sixty_times_in_an_hour() {
        // An hour is 2.4 s, and half a minute is 20 ms.
        let login = Login::with_reconnect_delay(Duration::from_millis(20));
        let (started_at, mut login_count) = (std::time::Instant::now(), 0);
        let mut log_in = |reason| {
            let result = login.log_in_with("made up", reason, |_| {
                login_count += 1;
                Ok(())
            });
            (result, login_count)
        };
        // Nothing has failed, so there are no pauses.
        while log_in(LoginReason::ByItself).0.is_ok() {
            assert!(started_at.elapsed() < Duration::from_secs(30), "it goes on for ever");
        }
        assert!(started_at.elapsed() >= Duration::from_millis(19 * 20), "{:?}", started_at.elapsed());
        let (result, login_count) = log_in(LoginReason::ByItself);
        assert!(matches!(&result, Err(ConnectionProblem::LoginPaused(text)) if text == TOO_MANY_LOGINS));
        assert_eq!(login_count, 60);
        assert!(login.has_problem() && login.next_try_at() > uptime_ms());
        assert!(log_in(LoginReason::UserAsked).0.is_ok(), "a user who clicks isn't stopped");

        login.wait_for_next_try(login.interruption_count());
        // The logins are counted in whole milliseconds, so it can be one less.
        assert!(started_at.elapsed() >= Duration::from_millis(2_399), "{:?}", started_at.elapsed());
        assert!(log_in(LoginReason::ByItself).0.is_ok(), "it goes on when the hour has passed");
    }

    #[test]
    fn both_connections_can_log_in_at_once_and_a_fourth_login_waits() {
        let login = Login::with_reconnect_delay(Duration::from_secs(2));
        let started_at = std::time::Instant::now();
        login.log_in_with("made up", LoginReason::ByItself, |_| Ok(())).expect("logged in");
        login.log_in(|_| Ok(())).expect("the connection that waits for new mail");
        login.log_in(|_| Ok(())).expect("one of them was lost, and the user opens a mail");
        assert!(started_at.elapsed() < Duration::from_secs(1), "{:?}", started_at.elapsed());

        thread::scope(|scope| {
            let fourth_login = scope.spawn(|| login.log_in(|_| Ok(started_at.elapsed())));
            thread::sleep(Duration::from_millis(300));
            let asked_at = login.log_in_with("made up", LoginReason::UserAsked, |_| Ok(started_at.elapsed()));
            let asked_at = asked_at.expect("logged in");
            assert!(asked_at < Duration::from_secs(1), "a user who clicks doesn't wait for it: {asked_at:?}");
            let fourth_at = fourth_login.join().expect("no panic").expect("logged in");
            assert!(fourth_at >= Duration::from_millis(1_990), "{fourth_at:?}");
        });
    }

    #[test]
    fn a_clock_that_is_set_back_makes_no_pause_longer() {
        let login = Login::default();
        let undecided = |_: &str| Err::<(), _>(ConnectionProblem::LoginUndecided("too busy".into()));
        login.log_in_with("made up", LoginReason::ByItself, undecided).expect_err("too busy");
        // Nobody can set back how long the computer has been on.
        let uptime = std::fs::read_to_string("/proc/uptime").expect("the uptime");
        let uptime_seconds: f64 =
            uptime.split(' ').next().and_then(|text| text.parse().ok()).expect("a number");
        let pause = login.next_try_at() as f64 / 1000.0 - uptime_seconds;
        assert!((50.0..=61.0).contains(&pause), "{pause} s");
    }

    #[test]
    fn an_unsteady_network_ends_one_pause_in_an_hour() {
        let login = Login::default();
        let undecided = |_: &str| Err::<(), _>(ConnectionProblem::LoginUndecided("too busy".into()));
        let pause_after_failure = || {
            login.log_in_with("made up", LoginReason::UserAsked, undecided).expect_err("too busy");
            login.end_pause();
            login.end_pause();
            (login.next_try_at() - uptime_ms() + 5_000) / 30_000
        };
        assert_eq!([(); 4].map(|()| pause_after_failure()), [1, 4, 8, 16], "in half minutes");
        login.lock_state().pause_ended_at = Some(uptime_ms() - 3_600_000);
        assert_eq!(pause_after_failure(), 1, "an hour later");
    }

    #[test]
    fn tries_that_never_reach_the_login_arent_counted() {
        let login = Login::with_reconnect_delay(Duration::from_millis(20));
        let lost = |_: &str| Err::<(), _>(ConnectionProblem::Lost("no route".into()));
        for _ in 0..100 {
            login.log_in_with("made up", LoginReason::ByItself, lost).expect_err("no route");
        }
        assert!(!login.has_problem() && login.log_in(|_| Ok(())).is_ok());
    }

    #[test]
    fn a_connection_that_is_lost_before_the_login_gives_no_pause() {
        let login = Login::default();
        login.log_in_with("made up", LoginReason::ByItself, |_| Ok(())).expect("logged in");
        for _ in 0..20 {
            let result = login.log_in(|_| Err::<(), _>(ConnectionProblem::Lost("no route".into())));
            assert!(matches!(result, Err(ConnectionProblem::Lost(_))), "{result:?}");
        }
        assert!(!login.has_problem());
    }

    #[test]
    fn a_change_ends_a_pause_but_not_at_once_after_a_login() {
        let login = Login::default();
        let undecided = |_: &str| Err::<(), _>(ConnectionProblem::LoginUndecided("too busy".into()));
        for _ in 0..5 {
            login.log_in_with("made up", LoginReason::UserAsked, undecided).expect_err("too busy");
        }
        assert_eq!(minutes(&login), 16);
        login.end_pause();
        let ms_left = login.next_try_at() - uptime_ms();
        assert!((25_000..=30_000).contains(&ms_left), "a network that comes and goes: {ms_left}");

        // The network comes back five minutes after the failed login, or the computer has slept that long.
        let login = Login::default();
        for _ in 0..5 {
            login.log_in_with("made up", LoginReason::UserAsked, undecided).expect_err("too busy");
        }
        login.lock_state().failed_at -= 300_000;
        login.lock_state().login_times.iter_mut().for_each(|login_at| *login_at -= 300_000);
        login.end_pause();
        let interruptions = login.interruption_count() - 1;
        login.wait_for_next_try(interruptions);
        login.log_in(|_| Ok(())).expect("the pause is over");
    }

    #[test]
    fn a_corrected_password_isnt_called_refused_before_the_server_has_seen_it() {
        let login = Login::default();
        let refused = |_: &str| Err::<(), _>(ConnectionProblem::LoginRefused("wrong password".into()));
        let lost = |_: &str| Err::<(), _>(ConnectionProblem::Lost("no route".into()));
        login.log_in_with("old", LoginReason::UserAsked, refused).expect_err("refused");
        login.log_in_with("new", LoginReason::UserAsked, lost).expect_err("no route");
        login.log_in_with("new", LoginReason::ByItself, |_| Ok(())).expect("the network is back");
    }

    #[derive(Debug, Clone, Copy, PartialEq)]
    enum ServerAnswer {
        Accepted,
        Refused,
        Undecided,
        Lost,
    }

    #[derive(Debug, Clone, Copy)]
    enum LoginEvent {
        /// The keyring gives a password.
        TryWith(&'static str, LoginReason, ServerAnswer),
        /// One of the connections is made again with the password that is known.
        TryAgain(ServerAnswer),
        PauseEnds,
    }

    #[test]
    fn a_password_is_only_called_refused_when_the_server_has_refused_it() {
        use ServerAnswer::{Accepted, Lost, Refused, Undecided};
        let answers = [Accepted, Refused, Undecided, Lost];
        let mut events = vec![LoginEvent::PauseEnds];
        for answer in answers {
            events.push(LoginEvent::TryAgain(answer));
            for password in ["old", "new"] {
                for reason in [LoginReason::ByItself, LoginReason::UserAsked] {
                    events.push(LoginEvent::TryWith(password, reason, answer));
                }
            }
        }
        let run = |events: &[LoginEvent]| {
            let login = Login::with_reconnect_delay(Duration::from_secs(3600));
            // Whether the server has refused the password that is known now, the last time that it answered.
            let is_refused = std::cell::Cell::new(false);
            for event in events {
                // The limits for how often the pill logs in have tests of their own.
                login.lock_state().login_times.clear();
                let (known_password, has_given_up) = {
                    let state = login.lock_state();
                    (state.password.clone(), state.has_given_up)
                };
                let connect = |reason, answer| {
                    let (is_refused, known_password) = (&is_refused, known_password.as_deref());
                    move |password: &str| {
                        is_refused.set(is_refused.get() && known_password == Some(password));
                        assert!(
                            reason == LoginReason::UserAsked || !has_given_up || !is_refused.get(),
                            "a refused password is sent again by itself: {events:?}"
                        );
                        if answer != Lost {
                            is_refused.set(answer == Refused);
                        }
                        match answer {
                            Accepted => Ok(()),
                            Refused => Err(ConnectionProblem::LoginRefused(password.into())),
                            Undecided => Err(ConnectionProblem::LoginUndecided("busy".into())),
                            Lost => Err(ConnectionProblem::Lost("no route".into())),
                        }
                    }
                };
                let (password, result) = match *event {
                    LoginEvent::PauseEnds => {
                        login.lock_state().next_try_at = 0;
                        continue;
                    }
                    LoginEvent::TryAgain(answer) => {
                        (known_password.clone(), login.log_in(connect(LoginReason::ByItself, answer)))
                    }
                    LoginEvent::TryWith(password, reason, answer) => {
                        (Some(password.into()), login.log_in_with(password, reason, connect(reason, answer)))
                    }
                };
                if let Err(ConnectionProblem::LoginGivenUp(text)) = result {
                    let password = password.expect("a password that was refused");
                    assert!(is_refused.get(), "the server hasn't seen it: {events:?}");
                    assert_eq!(text, password, "it is about another password: {events:?}");
                }
            }
            let state = login.lock_state();
            assert!(state.refused_logins <= state.failed_logins, "{events:?}");
            assert!(state.password.is_some() || state.failed_logins == 0, "{events:?}");
            assert!(state.failed_logins > 0 || state.pause_left() == 0, "{events:?}");
            (
                state.password.clone(),
                // More refused logins than this change nothing.
                state.refused_logins.min(MAX_REFUSED_LOGINS),
                state.failed_logins > 0,
                state.has_given_up,
                state.pause_left() > 0,
                state.problem.clone(),
                is_refused.get(),
            )
        };
        let states = ostrobar_fuzz::explore(&events, run);
        // The user has corrected the password, and the server hasn't seen the new one.
        assert!(states.keys().any(|(.., has_given_up, _, _, is_refused)| *has_given_up && !is_refused));
    }
}
