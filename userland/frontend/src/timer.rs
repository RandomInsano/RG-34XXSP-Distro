//! Counts time while something goes on, and says when something is due because of it. It has no clock: whoever uses it says
//! what time it is, and gets back what they asked for with [`Timer::every`].
//!
//! [`crate::idle`] counts how long nobody has pressed a button. Anything else can have a timer of its own, such as how
//! long a game is played: [`Timer::run`] when it starts or goes on, [`Timer::stop`] when it is paused, and
//! [`Timer::passed`] for the sum.

use std::time::Duration;

#[derive(Clone, Copy, Debug)]
struct Hook<What> {
    every: Duration,
    next: Duration,
    what: What,
}

/// A stopwatch that others can hook into. `What` is for them to choose: it tells one hook from another.
#[derive(Clone, Debug)]
pub struct Timer<What> {
    hooks: Vec<Hook<What>>,
    /// How much it had counted when it stopped last.
    counted: Duration,
    /// Since when it runs, if it does.
    since: Option<Duration>,
}

impl<What: Copy + PartialEq> Timer<What> {
    /// It stands at nothing.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            hooks: Vec::new(),
            counted: Duration::ZERO,
            since: None,
        }
    }

    /// Makes `what` due each time that this much more has been counted. It replaces what was said about it before; no time
    /// at all means never.
    pub fn every(&mut self, every: Duration, what: What, now: Duration) {
        self.hooks.retain(|hook| hook.what != what);
        if every > Duration::ZERO {
            let next = self.passed(now).saturating_add(every);
            self.hooks.push(Hook { every, next, what });
        }
    }

    /// Starts counting, or goes on.
    pub fn run(&mut self, now: Duration) {
        self.since = self.since.or(Some(now));
    }

    /// Stops counting, and keeps what was counted.
    pub fn stop(&mut self, now: Duration) {
        self.counted = self.passed(now);
        self.since = None;
    }

    /// Counts from nothing again. It still runs, or still does not.
    pub fn restart(&mut self, now: Duration) {
        self.counted = Duration::ZERO;
        self.since = self.since.map(|_| now);
        for hook in &mut self.hooks {
            hook.next = hook.every;
        }
    }

    /// How much was counted.
    #[must_use]
    pub fn passed(&self, now: Duration) -> Duration {
        let running = self.since.map(|since| now.saturating_sub(since));
        self.counted.saturating_add(running.unwrap_or_default())
    }

    /// Something that has become due, each only once. If more than its time has gone by, it does not come twice.
    pub fn take_due(&mut self, now: Duration) -> Option<What> {
        let passed = self.passed(now);
        let mut hooks = self.hooks.iter_mut();
        let hook = hooks.find(|hook| hook.next <= passed)?;
        hook.next = passed.saturating_add(hook.every);
        Some(hook.what)
    }

    /// How long until something is due, if anything ever is.
    #[must_use]
    pub fn wait(&self, now: Duration) -> Option<Duration> {
        self.since?;
        let next = self.hooks.iter().map(|hook| hook.next).min()?;
        Some(next.saturating_sub(self.passed(now)))
    }
}

impl<What: Copy + PartialEq> Default for Timer<What> {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn at(seconds: u64) -> Duration {
        Duration::from_secs(seconds)
    }

    fn timer(hooks: &[(u64, char)]) -> Timer<char> {
        let mut timer = Timer::new();
        for (every, what) in hooks {
            timer.every(at(*every), *what, at(0));
        }
        timer
    }

    #[test]
    fn everyone_is_told_when_their_time_has_come_and_again_after_that() {
        let mut timer = timer(&[(120, 'a'), (600, 'b')]);
        assert_eq!((timer.wait(at(5)), timer.take_due(at(999))), (None, None));
        timer.run(at(1000));
        assert_eq!(timer.wait(at(1050)), Some(at(70)));
        assert_eq!(timer.take_due(at(1119)), None);
        assert_eq!(timer.take_due(at(1120)), Some('a'));
        assert_eq!(timer.take_due(at(1120)), None);
        assert_eq!(timer.wait(at(1120)), Some(at(120)));
        assert_eq!(timer.take_due(at(1700)), Some('a'));
        assert_eq!(timer.take_due(at(1700)), Some('b'));
        assert_eq!(timer.take_due(at(1700)), None);
    }

    #[test]
    fn a_restart_counts_from_nothing() {
        let mut timer = timer(&[(120, 'a')]);
        timer.run(at(0));
        timer.restart(at(119));
        assert_eq!(timer.take_due(at(238)), None);
        assert_eq!(timer.take_due(at(239)), Some('a'));
    }

    #[test]
    fn a_game_is_not_played_while_it_is_paused() {
        let mut played = timer(&[(60, 'm')]);
        played.run(at(10));
        played.stop(at(50));
        assert_eq!(
            (played.passed(at(500)), played.wait(at(500))),
            (at(40), None)
        );
        played.run(at(500));
        // It ran already.
        played.run(at(510));
        assert_eq!(played.wait(at(510)), Some(at(10)));
        assert_eq!(played.take_due(at(520)), Some('m'));
        assert_eq!(played.passed(at(530)), at(70));
    }

    #[test]
    fn a_hook_can_be_changed_or_taken_away() {
        let mut timer = timer(&[(120, 'a')]);
        timer.run(at(0));
        timer.every(at(300), 'a', at(100));
        assert_eq!(timer.take_due(at(399)), None);
        assert_eq!(timer.take_due(at(400)), Some('a'));
        timer.every(at(0), 'a', at(400));
        assert_eq!(
            (timer.wait(at(400)), timer.take_due(at(9999))),
            (None, None)
        );
    }
}
