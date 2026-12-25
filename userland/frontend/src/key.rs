//! The handheld's buttons.

use std::fmt;
use std::str::FromStr;

/// A button of the handheld.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[expect(
    clippy::min_ident_chars,
    reason = "these letters are printed on the buttons"
)]
pub enum Key {
    /// Up on the direction pad.
    Up,
    /// Down on the direction pad.
    Down,
    /// Left on the direction pad.
    Left,
    /// Right on the direction pad.
    Right,
    /// The A button.
    A,
    /// The B button.
    B,
    /// The X button.
    X,
    /// The Y button.
    Y,
    /// The first left shoulder button.
    L1,
    /// The first right shoulder button.
    R1,
    /// The second left shoulder button.
    L2,
    /// The second right shoulder button.
    R2,
    /// The Select button.
    Select,
    /// The Start button.
    Start,
    /// The Menu button.
    Menu,
    /// The left stick, pressed.
    L3,
    /// The right stick, pressed.
    R3,
    /// The power button. Games never see it.
    Power,
}

/// What happened to a button.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// It went down.
    Pressed,
    /// It came up.
    Released,
}

/// The names test scripts use.
const NAMES: [(Key, &str); 18] = [
    (Key::Up, "UP"),
    (Key::Down, "DOWN"),
    (Key::Left, "LEFT"),
    (Key::Right, "RIGHT"),
    (Key::A, "A"),
    (Key::B, "B"),
    (Key::X, "X"),
    (Key::Y, "Y"),
    (Key::L1, "L1"),
    (Key::R1, "R1"),
    (Key::L2, "L2"),
    (Key::R2, "R2"),
    (Key::Select, "SELECT"),
    (Key::Start, "START"),
    (Key::Menu, "MENU"),
    (Key::L3, "L3"),
    (Key::R3, "R3"),
    (Key::Power, "POWER"),
];

/// The text is not the name of a button.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UnknownKey;

impl fmt::Display for UnknownKey {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("there is no button with this name")
    }
}

impl std::error::Error for UnknownKey {}

impl FromStr for Key {
    type Err = UnknownKey;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        NAMES
            .iter()
            .find(|(_, name)| *name == text)
            .map(|(key, _)| *key)
            .ok_or(UnknownKey)
    }
}

#[cfg(any(target_os = "linux", test))]
impl Key {
    /// A number for each button, for [`Self::from_number`].
    pub(crate) fn number(self) -> u8 {
        let place = NAMES.iter().position(|(key, _)| *key == self);
        place
            .and_then(|place| u8::try_from(place).ok())
            .unwrap_or(u8::MAX)
    }

    pub(crate) fn from_number(number: u8) -> Option<Self> {
        NAMES.get(usize::from(number)).map(|(key, _)| *key)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_name_gives_its_own_button() {
        for (key, name) in NAMES {
            assert_eq!(name.parse(), Ok(key));
            assert_eq!(Key::from_number(key.number()), Some(key));
        }
    }

    #[test]
    fn names_have_to_match_exactly() {
        for name in ["", "a", "UPP", " UP", "L4"] {
            assert_eq!(name.parse::<Key>(), Err(UnknownKey), "{name:?}");
        }
    }
}
