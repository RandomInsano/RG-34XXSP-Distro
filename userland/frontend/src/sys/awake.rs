//! Tells whether the handheld has only just woken up.

use std::fs;
use std::time::{Duration, Instant};

/// Shorter differences between the two clocks are only rounding.
const NAP: Duration = Duration::from_millis(300);

/// Compares a clock that stands still during sleep with one that does not.
#[derive(Debug)]
pub struct Awake {
    start: Instant,
    /// How long the handheld had slept at the last two looks.
    slept: [Duration; 2],
}

impl Awake {
    /// Starts watching.
    #[must_use]
    pub fn new() -> Self {
        let start = Instant::now();
        let slept = slept_since(start);
        Self {
            start,
            slept: [slept; 2],
        }
    }

    /// Has to be called every so often.
    pub fn look(&mut self) {
        let [_, last] = self.slept;
        self.slept = [last, slept_since(self.start)];
    }

    /// Whether the handheld slept since the look before the last one.
    #[must_use]
    pub fn has_just_woken(&self) -> bool {
        let [before, _] = self.slept;
        slept_since(self.start).saturating_sub(before) > NAP
    }
}

impl Default for Awake {
    fn default() -> Self {
        Self::new()
    }
}

/// How far the clock that never stops is ahead of `start`'s, plus something that never changes.
fn slept_since(start: Instant) -> Duration {
    let uptime = fs::read_to_string("/proc/uptime").unwrap_or_default();
    let seconds = uptime.split(' ').next().and_then(|text| text.parse().ok());
    let uptime = seconds.and_then(|seconds| Duration::try_from_secs_f64(seconds).ok());
    uptime.unwrap_or_default().saturating_sub(start.elapsed())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_handheld_that_stayed_awake_has_not_just_woken() {
        let mut awake = Awake::new();
        assert!(!awake.has_just_woken());
        awake.look();
        assert!(!awake.has_just_woken());
    }

    #[test]
    fn sleep_counts_until_the_second_look() {
        let mut awake = Awake::new();
        for slept in &mut awake.slept {
            *slept = slept.saturating_sub(Duration::from_secs(5));
        }
        assert!(awake.has_just_woken());
        awake.look();
        assert!(awake.has_just_woken());
        awake.look();
        assert!(!awake.has_just_woken());
    }
}
