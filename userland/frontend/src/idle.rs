//! What happens when the handheld is left alone: its screen rests, and later it goes to sleep. The menus and a paused game
//! both do that. Knows neither the screen nor the clock.

use std::time::Duration;

use crate::date;
use crate::key::Key;
use crate::timer::Timer;

/// How long nobody has to press a button until something happens. No time at all means never.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Patience {
    /// Until the screen rests.
    pub rest: Duration,
    /// Until the handheld goes to sleep.
    pub sleep: Duration,
}

/// What is due because nobody has pressed a button.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Due {
    /// The screen goes dark, but for the time and the battery.
    Rest,
    /// The handheld goes to sleep, unless something speaks against it. Then this comes again after the same time.
    Sleep,
}

/// How long the handheld has been left alone.
#[derive(Clone, Debug)]
pub struct Idle {
    untouched: Timer<Due>,
    patience: Patience,
    is_resting: bool,
}

impl Default for Idle {
    fn default() -> Self {
        Self::new(Patience::default())
    }
}

impl Idle {
    /// Left alone since the start.
    #[must_use]
    pub fn new(patience: Patience) -> Self {
        let mut untouched = Timer::new();
        untouched.every(patience.sleep, Due::Sleep, Duration::ZERO);
        untouched.every(patience.rest, Due::Rest, Duration::ZERO);
        untouched.run(Duration::ZERO);
        Self {
            untouched,
            patience,
            is_resting: false,
        }
    }

    /// Changes how long all of that takes.
    pub fn be_patient(&mut self, patience: Patience, now: Duration) {
        let before = std::mem::replace(&mut self.patience, patience);
        if before.sleep != patience.sleep {
            self.untouched.every(patience.sleep, Due::Sleep, now);
        }
        if before.rest != patience.rest {
            self.untouched.every(patience.rest, Due::Rest, now);
        }
    }

    /// Something that nobody has to press buttons for goes on, such as a game: that is not being left alone.
    pub fn is_busy(&mut self, now: Duration) {
        self.untouched.stop(now);
        self.untouched.restart(now);
        self.is_resting = false;
    }

    /// A button was pressed. When the screen rests, that only wakes it, and the answer is true.
    pub fn touch(&mut self, now: Duration) -> bool {
        self.untouched.restart(now);
        std::mem::take(&mut self.is_resting)
    }

    /// Whether this button does nothing now: not every one ends the screen's rest, and the others do not put sleep off.
    #[must_use]
    pub const fn ignores(&self, key: Key) -> bool {
        self.is_resting && !key.ends_rest()
    }

    /// What is due now, each once.
    pub fn take_due(&mut self, now: Duration) -> Option<Due> {
        self.untouched.run(now);
        let due = self.untouched.take_due(now)?;
        self.is_resting |= due == Due::Rest;
        Some(due)
    }

    /// Whether the screen rests.
    #[must_use]
    pub const fn is_resting(&self) -> bool {
        self.is_resting
    }

    /// How long until something is due.
    #[must_use]
    pub fn wait(&self, now: Duration) -> Option<Duration> {
        self.untouched.wait(now)
    }
}

/// What the resting screen shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RestView {
    /// `9:05`.
    pub time: String,
    /// `AM` or `PM`.
    pub half: &'static str,
    /// The battery's level in percent, if there is one.
    pub battery: Option<u8>,
    /// What the handheld may have been left alone for.
    pub job: Option<RestJob>,
}

/// What goes on while the screen rests, or has just ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RestJob {
    /// Games are being unpacked: which, and how many percent are done.
    Underway(String, u8),
    /// That a game is ready.
    Ready(String),
    /// That a game could not be unpacked.
    Failed(String),
}

/// The resting screen. It only changes with the minute and with what is being unpacked, so that it is hardly ever drawn.
#[derive(Clone, Debug, Default)]
pub struct RestFace {
    shown: Option<(u64, RestView)>,
}

impl RestFace {
    /// Looks at the time where the user is, in seconds since 1970. Says whether there is something else to show.
    pub fn look(&mut self, now: u64, battery: Option<u8>, job: Option<RestJob>) -> bool {
        let minute = now / 60;
        let shown = self.shown.as_ref();
        if shown.is_some_and(|(of, view)| *of == minute && view.job == job) {
            return false;
        }
        let (time, half) = date::clock(now);
        let view = RestView {
            time,
            half,
            battery,
            job,
        };
        self.shown = Some((minute, view));
        true
    }

    /// What to show, once the time is known.
    #[must_use]
    pub fn view(&self) -> Option<&RestView> {
        self.shown.as_ref().map(|(_, view)| view)
    }

    /// The screen rests no more: the next time starts afresh.
    pub fn forget(&mut self) {
        self.shown = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn at(seconds: u64) -> Duration {
        Duration::from_secs(seconds)
    }

    const USUAL: Patience = Patience {
        rest: at(120),
        sleep: at(600),
    };

    fn idle() -> Idle {
        let mut idle = Idle::new(USUAL);
        assert_eq!(idle.take_due(at(0)), None);
        idle
    }

    #[test]
    fn it_rests_and_then_sleeps_and_the_press_that_wakes_it_does_nothing_else() {
        let mut idle = idle();
        assert!(!idle.touch(at(100)));
        assert_eq!(idle.take_due(at(219)), None);
        assert_eq!(idle.take_due(at(220)), Some(Due::Rest));
        assert!(idle.is_resting() && idle.touch(at(230)));
        assert!(!idle.is_resting() && !idle.touch(at(231)));
        assert_eq!(idle.take_due(at(351)), Some(Due::Rest));
        let mut due = Vec::new();
        for second in 352..=831 {
            due.extend(idle.take_due(at(second)));
        }
        assert_eq!(due.last(), Some(&Due::Sleep));
        assert!(due.iter().rev().skip(1).all(|due| *due == Due::Rest));
    }

    #[test]
    fn the_shoulder_buttons_the_sticks_and_power_do_not_end_the_rest() {
        let mut idle = idle();
        assert!(!idle.ignores(Key::L1));
        assert_eq!(idle.take_due(at(120)), Some(Due::Rest));
        for key in [Key::L1, Key::R2, Key::L3, Key::Power] {
            assert!(idle.ignores(key), "{key:?}");
        }
        for key in [
            Key::Down,
            Key::A,
            Key::Y,
            Key::Start,
            Key::Select,
            Key::Menu,
        ] {
            assert!(!idle.ignores(key), "{key:?}");
        }
    }

    #[test]
    fn a_screen_that_never_rests_still_sleeps() {
        let mut idle = idle();
        idle.be_patient(
            Patience {
                rest: at(0),
                ..USUAL
            },
            at(60),
        );
        assert_eq!(idle.take_due(at(599)), None);
        assert_eq!(idle.take_due(at(600)), Some(Due::Sleep));
        assert!(!idle.is_resting());
        idle.be_patient(Patience::default(), at(601));
        assert_eq!(
            (idle.take_due(at(99_999)), idle.wait(at(601))),
            (None, None)
        );
    }

    #[test]
    fn a_game_that_is_played_is_not_left_alone() {
        let mut idle = idle();
        for minute in 1..60 {
            idle.is_busy(at(minute * 60));
            assert_eq!(idle.wait(at(minute * 60)), None);
        }
        assert_eq!(idle.take_due(at(3600)), None);
        assert_eq!(idle.take_due(at(3719)), None);
        assert_eq!(idle.take_due(at(3720)), Some(Due::Rest));
    }

    #[test]
    fn the_resting_screen_changes_only_with_the_minute() {
        let mut face = RestFace::default();
        assert_eq!(face.view(), None);
        // 24 December 2026, 14:30.
        assert!(face.look(1_798_122_600, Some(72), None));
        let first = face.view().unwrap().clone();
        assert_eq!((&*first.time, first.half), ("2:30", "PM"));
        assert!(!face.look(1_798_122_659, Some(71), None));
        assert_eq!(face.view(), Some(&first));
        let job = Some(RestJob::Underway("Unpacking Trip".to_owned(), 7));
        assert!(face.look(1_798_122_659, Some(71), job.clone()));
        assert!(!face.look(1_798_122_659, Some(71), job));
        assert!(face.look(1_798_122_660, Some(71), None));
        let next = face.view().unwrap();
        assert_eq!((&*next.time, next.battery), ("2:31", Some(71)));
    }
}
