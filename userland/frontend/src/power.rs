//! The menu that the power button opens over whatever is on the screen, and what can be chosen in it.

use crate::key::Key;

/// A way to switch the handheld off. Closing the lid puts it to sleep, and so does leaving it alone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Off {
    /// It comes back to the same place.
    Hibernate,
    /// It starts on the home screen.
    ShutDown,
}

impl Off {
    const ALL: [Self; 2] = [Self::Hibernate, Self::ShutDown];

    const fn label(self) -> &'static str {
        match self {
            Self::Hibernate => "Hibernate",
            Self::ShutDown => "Shut down",
        }
    }

    /// Said while it switches off.
    #[must_use]
    pub const fn title(self) -> &'static str {
        match self {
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
    pub rows: Vec<&'static str>,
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
    offers: &'static [Off],
}

impl Default for PowerMenu {
    fn default() -> Self {
        Self {
            at: Off::Hibernate,
            offers: &Off::ALL,
        }
    }
}

impl PowerMenu {
    /// For a handheld whose games drive is not set up: there is nothing to come back to yet.
    #[must_use]
    pub const fn without_drive() -> Self {
        Self {
            at: Off::ShutDown,
            offers: &[Off::ShutDown],
        }
    }

    fn place(self) -> usize {
        let place = self.offers.iter().position(|off| *off == self.at);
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
        self.at = self.offers.get(next).copied().unwrap_or(self.at);
        Pressed::Nothing
    }

    /// What it shows.
    #[must_use]
    pub fn view(self, situation: Situation<'_>) -> PowerView {
        PowerView {
            rows: self.offers.iter().map(|off| off.label()).collect(),
            focus: self.place(),
            about: if self.offers.contains(&Off::Hibernate) {
                about(self.at, situation)
            } else {
                "Switches off. Next time it starts, you choose again.".to_owned()
            },
        }
    }
}

fn about(off: Off, Situation { game, is_unpacking }: Situation<'_>) -> String {
    let mut text = game.map_or_else(
        || "Switches off.".to_owned(),
        |game| format!("Saves your place in {game} and switches off."),
    );
    text += match (off, game) {
        (Off::Hibernate, Some(_)) => " Turn it on again to go on playing.",
        (Off::Hibernate, None) => " Turn it on again to come back here.",
        (Off::ShutDown, _) => " Next time it starts on the home screen.",
    };
    if is_unpacking {
        text += " Unpacking goes on then.";
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_starts_on_hibernate_and_stays_within_its_rows() {
        let mut menu = PowerMenu::default();
        assert_eq!(menu.press(Key::Up), Pressed::Nothing);
        assert_eq!(menu.press(Key::A), Pressed::Chose(Off::Hibernate));
        for _ in 0..5 {
            menu.press(Key::Down);
        }
        assert_eq!(menu.press(Key::A), Pressed::Chose(Off::ShutDown));
        assert_eq!(menu.press(Key::Power), Pressed::Close);
        assert_eq!(menu.press(Key::B), Pressed::Close);
        assert_eq!(menu.press(Key::Menu), Pressed::Nothing);
    }

    #[test]
    fn without_a_drive_it_only_shuts_down() {
        let mut menu = PowerMenu::without_drive();
        menu.press(Key::Up);
        menu.press(Key::Down);
        let view = menu.view(Situation::default());
        assert_eq!((&*view.rows, view.focus), (&["Shut down"][..], 0));
        assert!(view.about.ends_with("you choose again."));
        assert_eq!(menu.press(Key::A), Pressed::Chose(Off::ShutDown));
    }

    #[test]
    fn it_says_what_becomes_of_the_game_and_of_unpacking() {
        let menu = PowerMenu::default();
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
