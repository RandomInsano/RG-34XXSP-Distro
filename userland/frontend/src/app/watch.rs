//! Decides when a game no longer works and has to be closed. Knows neither the game nor the clock.

use std::time::Duration;

use crate::key::Action;
use crate::player::link::Answer;

/// Between two questions whether the game still works.
const ASK_EVERY: Duration = Duration::from_secs(5);
/// A game that was silent for this long is closed. Some stop for seconds while they load.
const SILENT_AT_MOST: Duration = Duration::from_secs(20);
/// Until the first answer: starting can take a minute, when a Nintendo 64 game is new.
const START_AT_MOST: Duration = Duration::from_secs(120);
/// Holding Menu for this long closes a game that has not seen it.
const HOLD: Duration = Duration::from_secs(3);

/// What to do now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Step {
    /// Nothing, for this long, unless something happens.
    Wait(Duration),
    /// Ask the game whether it still works.
    Ask,
    /// Close the game.
    Close,
}

/// All times are since the start of the game.
#[derive(Debug, Default)]
pub(super) struct Watch {
    heard: Option<Duration>,
    ask_at: Duration,
    /// Since when Menu is held, or a press of Power is known, without an answer.
    unanswered: Option<Duration>,
}

impl Watch {
    /// Something happened to the Menu button.
    pub(super) const fn note_menu(&mut self, action: Action, now: Duration) {
        self.unanswered = match action {
            Action::Pressed => Some(now),
            Action::Released => None,
        };
    }

    /// Power was pressed. A game that is still starting sees that later.
    pub(super) const fn note_power(&mut self, now: Duration) {
        if self.heard.is_some() {
            self.unanswered = Some(now);
        }
    }

    pub(super) const fn hear(&mut self, answer: Answer, now: Duration) {
        self.heard = Some(now);
        if matches!(answer, Answer::SawPress) {
            self.unanswered = None;
        }
    }

    pub(super) fn next(&mut self, now: Duration) -> Step {
        let silent = self
            .heard
            .map_or(START_AT_MOST, |heard| heard.saturating_add(SILENT_AT_MOST));
        let held = self.unanswered.map(|since| since.saturating_add(HOLD));
        let close_at = held.map_or(silent, |held| held.min(silent));
        if now >= close_at {
            return Step::Close;
        }
        if now >= self.ask_at {
            self.ask_at = now.saturating_add(ASK_EVERY);
            return Step::Ask;
        }
        Step::Wait(close_at.min(self.ask_at).saturating_sub(now))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn at(seconds: u64) -> Duration {
        Duration::from_secs(seconds)
    }

    fn answering(until: u64) -> Watch {
        let mut watch = Watch::default();
        for second in 0..=until {
            assert_ne!(watch.next(at(second)), Step::Close);
            watch.hear(Answer::Here, at(second));
        }
        watch
    }

    #[test]
    fn a_game_that_answers_is_left_alone() {
        let mut watch = answering(1000);
        assert_eq!(watch.next(at(1001)), Step::Wait(at(4)));
        assert_eq!(watch.next(at(1005)), Step::Ask);
    }

    #[test]
    fn a_silent_game_is_asked_and_then_closed() {
        let mut watch = answering(10);
        assert_eq!(watch.next(at(15)), Step::Ask);
        assert_eq!(watch.next(at(29)), Step::Ask);
        assert_eq!(watch.next(at(29)), Step::Wait(at(1)));
        assert_eq!(watch.next(at(30)), Step::Close);
    }

    #[test]
    fn starting_may_take_longer_but_not_forever() {
        let mut watch = Watch::default();
        assert_eq!(watch.next(at(119)), Step::Ask);
        assert_eq!(watch.next(at(120)), Step::Close);
    }

    #[test]
    fn holding_menu_closes_a_game_that_has_not_seen_it() {
        let mut watch = answering(10);
        watch.note_menu(Action::Pressed, at(11));
        // An answer to an earlier question.
        watch.hear(Answer::Here, at(11));
        assert_ne!(watch.next(at(13)), Step::Close);
        assert_eq!(watch.next(at(14)), Step::Close);
    }

    #[test]
    fn a_tap_on_power_closes_a_game_that_does_not_see_it_unless_it_is_starting() {
        let mut watch = answering(10);
        watch.note_power(at(11));
        assert_ne!(watch.next(at(13)), Step::Close);
        assert_eq!(watch.next(at(14)), Step::Close);
        let mut watch = Watch::default();
        watch.note_power(at(1));
        assert_ne!(watch.next(at(10)), Step::Close);
    }

    #[test]
    fn menu_does_not_close_a_game_that_saw_it_or_when_it_is_let_go() {
        let mut watch = answering(10);
        watch.note_menu(Action::Pressed, at(11));
        watch.hear(Answer::SawPress, at(11));
        assert_ne!(watch.next(at(15)), Step::Close);
        watch.note_menu(Action::Pressed, at(16));
        watch.note_menu(Action::Released, at(18));
        assert_ne!(watch.next(at(20)), Step::Close);
    }
}
