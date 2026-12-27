//! The menu of a paused game, with the list of its saves.

use crate::key::Key;
use crate::text;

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

/// What the menu shows. Saves are named by their place in the list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Page {
    /// The choices.
    Menu,
    /// The saves, to load one.
    Saves(usize),
    /// Whether to delete this one.
    Delete(usize, Answer),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Answer {
    Keep,
    Delete,
}

/// What the user wants done.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Wish {
    Resume,
    Save,
    SaveAndQuit,
    Quit,
    Load(usize),
    Delete(usize),
}

/// The menu, and what the game has to say in it.
#[derive(Debug)]
pub(super) struct Pause {
    choice: Choice,
    pub(super) page: Page,
    /// What became of a choice, shown beside it.
    pub(super) note: Option<(Choice, &'static str)>,
    /// The save the buttons act on could not be loaded.
    pub(super) is_unloadable: bool,
}

impl Pause {
    pub(super) const fn new() -> Self {
        Self {
            choice: Choice::Resume,
            page: Page::Menu,
            note: None,
            is_unloadable: false,
        }
    }

    /// Presses a button. `count` is how many saves there are.
    pub(super) fn press(&mut self, key: Key, count: usize) -> Option<Wish> {
        if key == Key::Menu {
            return Some(Wish::Resume);
        }
        self.is_unloadable = false;
        match self.page {
            Page::Menu => self.press_in_menu(key, count),
            Page::Saves(place) => self.press_in_saves(key, (place, count)),
            Page::Delete(place, answer) => self.press_in_question(key, (place, count), answer),
        }
    }

    fn press_in_menu(&mut self, key: Key, count: usize) -> Option<Wish> {
        let choices = choices(count);
        let place = choices.iter().position(|choice| *choice == self.choice);
        let place = place.unwrap_or_default();
        let next = if key == Key::Up {
            place.saturating_sub(1)
        } else if key == Key::Down {
            place.saturating_add(1)
        } else if key == Key::A {
            return match self.choice {
                Choice::Resume => Some(Wish::Resume),
                Choice::Save => Some(Wish::Save),
                Choice::SaveAndQuit => Some(Wish::SaveAndQuit),
                Choice::Quit => Some(Wish::Quit),
                Choice::Load => {
                    self.page = Page::Saves(0);
                    None
                }
            };
        } else {
            return (key == Key::B).then_some(Wish::Resume);
        };
        if let Some(choice) = choices.get(next) {
            self.choice = *choice;
        }
        None
    }

    fn press_in_saves(&mut self, key: Key, (place, count): (usize, usize)) -> Option<Wish> {
        self.page = if key == Key::Up {
            Page::Saves(place.saturating_sub(1))
        } else if key == Key::Down {
            Page::Saves(place.saturating_add(1).min(count.saturating_sub(1)))
        } else if key == Key::B {
            Page::Menu
        } else if key == Key::X {
            Page::Delete(place, Answer::Keep)
        } else {
            return (key == Key::A).then_some(Wish::Load(place));
        };
        None
    }

    fn press_in_question(
        &mut self,
        key: Key,
        (place, count): (usize, usize),
        answer: Answer,
    ) -> Option<Wish> {
        if key == Key::Up {
            self.page = Page::Delete(place, Answer::Keep);
        } else if key == Key::Down {
            self.page = Page::Delete(place, Answer::Delete);
        } else if key == Key::A && answer == Answer::Delete {
            match count.checked_sub(2) {
                Some(last) => self.page = Page::Saves(place.min(last)),
                None => self.close_saves(Choice::Resume),
            }
            return Some(Wish::Delete(place));
        } else if key == Key::A || key == Key::B {
            self.page = Page::Saves(place);
        }
        None
    }

    /// Back to the choices, at this one.
    pub(super) const fn close_saves(&mut self, choice: Choice) {
        (self.page, self.choice) = (Page::Menu, choice);
    }

    /// The choices with their values, and which of them the buttons act on.
    pub(super) fn rows(&self, count: usize) -> (Vec<(&'static str, String)>, usize) {
        let choices = choices(count);
        let focus = choices.iter().position(|choice| *choice == self.choice);
        let row = |choice: &Choice| {
            let note = self.note.filter(|(about, _)| about == choice);
            let value = match note {
                Some((_, note)) => note.to_owned(),
                None if *choice == Choice::Load => text::saves(count),
                None => String::new(),
            };
            (label(*choice), value)
        };
        (choices.iter().map(row).collect(), focus.unwrap_or_default())
    }
}

/// There is nothing to load until there is a save.
fn choices(count: usize) -> Vec<Choice> {
    let mut choices = ALL.to_vec();
    choices.retain(|choice| *choice != Choice::Load || count > 0);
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

    /// Presses these one after the other, and gives what the last one asks for.
    fn press(pause: &mut Pause, keys: &[Key], count: usize) -> Option<Wish> {
        let mut wish = None;
        for key in keys {
            wish = pause.press(*key, count);
        }
        wish
    }

    #[test]
    fn there_is_nothing_to_load_until_there_is_a_save() {
        let mut pause = Pause::new();
        assert_eq!(pause.rows(0).0.len(), 4);
        for key in [Key::Up, Key::Down, Key::Left, Key::X] {
            assert_eq!(pause.press(key, 0), None);
        }
        assert_eq!(pause.press(Key::A, 0), Some(Wish::Save));
        pause.note = Some((Choice::Save, "Saved"));
        assert_eq!(pause.press(Key::Down, 1), None);
        let (rows, focus) = pause.rows(1);
        assert_eq!(rows[1], ("Save state", "Saved".to_owned()));
        assert_eq!(rows[focus], ("Load state", "1 save".to_owned()));
        assert_eq!(pause.press(Key::B, 1), Some(Wish::Resume));
    }

    #[test]
    fn the_last_choice_is_the_end() {
        let mut pause = Pause::new();
        assert_eq!(press(&mut pause, &[Key::Down; 9], 0), None);
        assert_eq!(pause.press(Key::A, 0), Some(Wish::Quit));
    }

    #[test]
    fn a_save_is_picked_from_the_list_and_back_leads_to_the_menu() {
        let mut pause = Pause::new();
        press(&mut pause, &[Key::Down, Key::Down, Key::A], 3);
        assert_eq!(pause.page, Page::Saves(0));
        press(&mut pause, &[Key::Down; 5], 3);
        assert_eq!(pause.press(Key::A, 3), Some(Wish::Load(2)));
        assert_eq!(pause.press(Key::B, 3), None);
        assert_eq!((pause.page, pause.rows(3).1), (Page::Menu, 2));
        pause.press(Key::A, 3);
        assert_eq!(pause.press(Key::Menu, 3), Some(Wish::Resume));
    }

    #[test]
    fn deleting_is_asked_first_and_the_next_save_takes_its_place() {
        let mut pause = Pause::new();
        press(&mut pause, &[Key::Down, Key::Down, Key::A, Key::Down], 2);
        assert_eq!(press(&mut pause, &[Key::X, Key::A], 2), None);
        assert_eq!(pause.page, Page::Saves(1));
        let deletes = [Key::X, Key::Down, Key::A];
        assert_eq!(press(&mut pause, &deletes, 2), Some(Wish::Delete(1)));
        assert_eq!(pause.page, Page::Saves(0));
        assert_eq!(press(&mut pause, &deletes, 1), Some(Wish::Delete(0)));
        assert_eq!((pause.page, pause.rows(0).1), (Page::Menu, 0));
    }
}
