//! What the screens share: moving through a list, and the parts of a page.

use super::Screen;
use super::view::{AskView, Body, Hint, Row};
use super::world::World;
use crate::key::Key;
use crate::text;
use crate::wifi::Name;

/// What a button press leads to.
#[derive(Debug)]
pub(crate) enum Step {
    /// The same screen, perhaps changed.
    Stay,
    /// The screen before.
    Back,
    /// Another screen, which Back leaves again.
    Open(Box<Screen>),
    /// The page of the game that this was about, then perhaps a screen on top of it.
    ToGame(Option<Box<Screen>>),
    /// The settings.
    ToSettings,
    /// The Wi-Fi networks, at this one.
    ToWifi(Name),
}

impl Step {
    pub(crate) fn open(screen: Screen) -> Self {
        Self::Open(Box::new(screen))
    }
}

/// What a screen has to show. What all screens have in common is added later.
#[derive(Debug)]
pub(crate) struct Page {
    pub(crate) title: String,
    /// Said at the top right. If there is nothing to say, that place tells what goes on in the background.
    pub(crate) aside: Option<String>,
    pub(crate) body: Body,
    pub(crate) hints: Vec<Hint>,
}

pub(crate) fn hint(button: &'static str, effect: impl Into<String>) -> Hint {
    let effect = effect.into();
    Hint { button, effect }
}

/// What A does, and that B goes back.
pub(crate) fn hints(effect: &str) -> Vec<Hint> {
    vec![hint("A", effect), hint("B", "Back")]
}

/// A place in a list.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Cursor(pub(crate) usize);

/// What a button did in a list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Pressed {
    /// A chose the item at this place.
    Chosen(usize),
    Back,
    /// It moved, or tried to.
    Moved,
    Other(Key),
}

impl Cursor {
    /// The place, or the last one if the list has become shorter.
    pub(crate) fn within(self, count: usize) -> usize {
        self.0.min(count.saturating_sub(1))
    }

    pub(crate) fn press(&mut self, key: Key, count: usize) -> Pressed {
        let place = self.within(count);
        if key == Key::Up {
            self.0 = place.saturating_sub(1);
        } else if key == Key::Down {
            self.0 = Self(place.saturating_add(1)).within(count);
        } else if key == Key::B {
            return Pressed::Back;
        } else if key != Key::A {
            return Pressed::Other(key);
        } else if count > 0 {
            return Pressed::Chosen(place);
        }
        Pressed::Moved
    }
}

/// A question. The title at the top is the game's or the setting's.
pub(crate) fn ask(about: &str, question: AskView) -> Page {
    Page {
        title: about.to_owned(),
        aside: None,
        body: Body::Ask(question),
        hints: hints("Select"),
    }
}

/// A row with only a label.
pub(crate) fn plain(label: impl Into<String>) -> Row {
    Row::new(label, "")
}

/// `About 3 min`, or something for a time too short to matter.
pub(crate) fn minutes(seconds: u64, short: &str) -> String {
    if seconds < 30 {
        short.to_owned()
    } else {
        format!("About {} min", seconds.div_ceil(60))
    }
}

/// The time unpacking takes, in the middle of a sentence.
pub(crate) fn time_in_words(seconds: u64) -> String {
    minutes(seconds, "a few seconds").replace("About", "about")
}

/// The names of games in a sentence: `Contra and Kirby`.
pub(crate) fn and(names: &[String]) -> String {
    let Some((last, others)) = names.split_last() else {
        return String::new();
    };
    if others.is_empty() {
        last.clone()
    } else {
        format!("{} and {last}", others.join(", "))
    }
}

/// The same text, starting with a capital letter.
pub(crate) fn capital(text: &str) -> String {
    let mut letters = text.chars();
    let first = letters.next().map(|first| first.to_uppercase().to_string());
    first.unwrap_or_default() + letters.as_str()
}

/// How much of the room for unpacked games is taken.
pub(crate) fn space_used(world: &World) -> String {
    let unpacked = world.storage.unpacked.values();
    let used = unpacked.fold(0_u64, |sum, game| sum.saturating_add(game.size()));
    format!(
        "{} of {} used",
        text::size(used),
        text::size(world.storage.space.limit)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cursor_stays_in_its_list() {
        let mut cursor = Cursor::default();
        assert_eq!(cursor.press(Key::Up, 2), Pressed::Moved);
        assert_eq!(cursor.press(Key::A, 2), Pressed::Chosen(0));
        for _ in 0..3 {
            cursor.press(Key::Down, 2);
        }
        assert_eq!(cursor.press(Key::A, 2), Pressed::Chosen(1));
        assert_eq!(cursor.press(Key::A, 1), Pressed::Chosen(0));
        assert_eq!(cursor.press(Key::A, 0), Pressed::Moved);
        assert_eq!(cursor.press(Key::X, 0), Pressed::Other(Key::X));
    }

    #[test]
    fn times_and_names_read_well() {
        assert_eq!(minutes(29, "Soon"), "Soon");
        assert_eq!(minutes(61, "Soon"), "About 2 min");
        let names = ["A", "B", "C"].map(str::to_owned);
        assert_eq!(and(&names), "A, B and C");
        assert_eq!(and(&[]), "");
        assert_eq!(capital("über"), "Über");
    }
}
