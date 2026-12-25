//! The menu that the power button opens over whatever is on the screen, and what can be chosen in it.

use crate::key::Key;

/// A way to put the handheld away.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Off {
    /// It keeps everything in memory, and is back at once.
    Sleep,
    /// It switches off, and comes back to the same place.
    Hibernate,
    /// It switches off, and starts on the home screen.
    ShutDown,
}

impl Off {
    const ALL: [Self; 3] = [Self::Sleep, Self::Hibernate, Self::ShutDown];

    const fn label(self) -> &'static str {
        match self {
            Self::Sleep => "Sleep",
            Self::Hibernate => "Hibernate",
            Self::ShutDown => "Shut down",
        }
    }

    /// Said while it switches off.
    #[must_use]
    pub const fn title(self) -> &'static str {
        match self {
            Self::Sleep => "",
            Self::Hibernate => "Hibernating",
            Self::ShutDown => "Shutting down",
        }
    }
}

/// What switching off would interrupt.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Situation<'a> {
    /// The name of the game that is played.
    pub game: Option<&'a str>,
    /// Games are being unpacked.
    pub is_unpacking: bool,
}

/// The menu, as plain data.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PowerView {
    /// What can be chosen.
    pub rows: [&'static str; 3],
    /// The row the buttons act on.
    pub focus: usize,
    /// What that will do.
    pub about: String,
}

/// What a button did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pressed {
    /// It moved, or nothing.
    Nothing,
    /// The menu goes.
    Close,
    /// Something was chosen.
    Chose(Off),
}

/// The menu while it is open.
#[derive(Clone, Copy, Debug)]
pub struct PowerMenu {
    at: Off,
}

impl Default for PowerMenu {
    fn default() -> Self {
        Self { at: Off::Sleep }
    }
}

impl PowerMenu {
    fn place(self) -> usize {
        let place = Off::ALL.iter().position(|off| *off == self.at);
        place.unwrap_or_default()
    }

    /// Presses a button.
    pub fn press(&mut self, key: Key) -> Pressed {
        let next = if key == Key::Up {
            self.place().saturating_sub(1)
        } else if key == Key::Down {
            self.place().saturating_add(1)
        } else if key == Key::B || key == Key::Power {
            return Pressed::Close;
        } else if key == Key::A {
            return Pressed::Chose(self.at);
        } else {
            return Pressed::Nothing;
        };
        self.at = Off::ALL.get(next).copied().unwrap_or(self.at);
        Pressed::Nothing
    }

    /// What it shows.
    #[must_use]
    pub fn view(self, situation: Situation<'_>) -> PowerView {
        PowerView {
            rows: Off::ALL.map(Off::label),
            focus: self.place(),
            about: about(self.at, situation),
        }
    }
}

fn about(off: Off, Situation { game, is_unpacking }: Situation<'_>) -> String {
    let start = game.map_or_else(
        || "Switches off.".to_owned(),
        |game| format!("Saves your place in {game} and switches off."),
    );
    let (mut text, later) = match (off, game) {
        (Off::Sleep, _) => (
            "Wakes right away. Uses a little battery.".to_owned(),
            " Unpacking waits until then.",
        ),
        (Off::Hibernate, Some(_)) => (
            format!("{start} Turn it on again to go on playing."),
            " Unpacking goes on then.",
        ),
        (Off::Hibernate, None) => (
            format!("{start} Turn it on again to come back here."),
            " Unpacking goes on then.",
        ),
        (Off::ShutDown, _) => (
            format!("{start} Next time it starts on the home screen."),
            " Unpacking goes on then.",
        ),
    };
    if is_unpacking {
        text += later;
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_starts_on_sleep_and_stays_within_its_rows() {
        let mut menu = PowerMenu::default();
        assert_eq!(menu.press(Key::Up), Pressed::Nothing);
        assert_eq!(menu.press(Key::A), Pressed::Chose(Off::Sleep));
        for _ in 0..5 {
            menu.press(Key::Down);
        }
        assert_eq!(menu.press(Key::A), Pressed::Chose(Off::ShutDown));
        assert_eq!(menu.press(Key::Power), Pressed::Close);
        assert_eq!(menu.press(Key::B), Pressed::Close);
        assert_eq!(menu.press(Key::Menu), Pressed::Nothing);
    }

    #[test]
    fn it_says_what_becomes_of_the_game_and_of_unpacking() {
        let mut menu = PowerMenu::default();
        menu.press(Key::Down);
        let playing = Situation {
            game: Some("Alpha"),
            is_unpacking: true,
        };
        assert_eq!(
            menu.view(playing).about,
            "Saves your place in Alpha and switches off. Turn it on again to go on playing. Unpacking goes on then."
        );
        assert_eq!(
            menu.view(Situation::default()).about,
            "Switches off. Turn it on again to come back here."
        );
    }
}
