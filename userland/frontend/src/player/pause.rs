//! The menu of a paused game.

use crate::key::Key;

/// What can be chosen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Choice {
    Resume,
    Save,
    Load,
    SaveAndQuit,
    Quit,
}

const ALL: [Choice; 5] = [
    Choice::Resume,
    Choice::Save,
    Choice::Load,
    Choice::SaveAndQuit,
    Choice::Quit,
];

/// The menu, and what the game has to say in it.
#[derive(Debug)]
pub(super) struct Pause {
    choice: Choice,
    /// What became of a choice, shown beside it.
    pub(super) note: Option<(Choice, &'static str)>,
}

impl Pause {
    pub(super) const fn new() -> Self {
        Self {
            choice: Choice::Resume,
            note: None,
        }
    }

    /// Presses a button. `newest` is when the newest save was made, if there is one.
    pub(super) fn press(&mut self, key: Key, newest: Option<&str>) -> Option<Choice> {
        let choices = choices(newest);
        let place = choices.iter().position(|choice| *choice == self.choice);
        let place = place.unwrap_or_default();
        let next = if key == Key::Up {
            place.saturating_sub(1)
        } else if key == Key::Down {
            place.saturating_add(1)
        } else if key == Key::A {
            return Some(self.choice);
        } else {
            let resumes = key == Key::B || key == Key::Menu;
            return resumes.then_some(Choice::Resume);
        };
        if let Some(choice) = choices.get(next) {
            self.choice = *choice;
        }
        None
    }

    /// The rows with their values, and which of them the buttons act on.
    pub(super) fn rows(&self, newest: Option<&str>) -> (Vec<(&'static str, String)>, usize) {
        let choices = choices(newest);
        let focus = choices.iter().position(|choice| *choice == self.choice);
        let row = |choice: &Choice| {
            let note = self.note.filter(|(about, _)| about == choice);
            let when = newest.filter(|_| *choice == Choice::Load).map(short);
            let value = note.map(|(_, note)| note).or(when).unwrap_or_default();
            (label(*choice), value.to_owned())
        };
        (choices.iter().map(row).collect(), focus.unwrap_or_default())
    }
}

/// The time of day only if it was today: a date with it is wider than the row.
fn short(when: &str) -> &str {
    match when.split_once(", ") {
        Some((day, _)) if day != "Today" => day,
        _ => when,
    }
}

fn choices(newest: Option<&str>) -> Vec<Choice> {
    let mut choices = ALL.to_vec();
    choices.retain(|choice| *choice != Choice::Load || newest.is_some());
    choices
}

const fn label(choice: Choice) -> &'static str {
    match choice {
        Choice::Resume => "Resume",
        Choice::Save => "Save state",
        Choice::Load => "Load state",
        Choice::SaveAndQuit => "Save and quit",
        Choice::Quit => "Quit without saving",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn there_is_nothing_to_load_until_there_is_a_save() {
        let mut pause = Pause::new();
        assert_eq!(pause.rows(None).0.len(), 4);
        for key in [Key::Up, Key::Down, Key::Left, Key::X] {
            assert_eq!(pause.press(key, None), None);
        }
        assert_eq!(pause.press(Key::A, None), Some(Choice::Save));
        pause.note = Some((Choice::Save, "Saved"));
        assert_eq!(pause.press(Key::Down, Some("Just now")), None);
        let (rows, focus) = pause.rows(Some("Just now"));
        assert_eq!(rows[1], ("Save state", "Saved".to_owned()));
        assert_eq!(rows[focus], ("Load state", "Just now".to_owned()));
        assert_eq!(pause.press(Key::B, None), Some(Choice::Resume));
    }

    #[test]
    fn a_long_time_is_cut_short() {
        assert_eq!(short("Just now"), "Just now");
        assert_eq!(short("Today, 9:05 PM"), "Today, 9:05 PM");
        assert_eq!(short("Yesterday, 9:05 PM"), "Yesterday");
        assert_eq!(short("December 22 2025, 9:05 PM"), "December 22 2025");
    }

    #[test]
    fn the_last_choice_is_the_end() {
        let mut pause = Pause::new();
        for _ in 0..9 {
            pause.press(Key::Down, None);
        }
        assert_eq!(pause.press(Key::A, None), Some(Choice::Quit));
    }
}
