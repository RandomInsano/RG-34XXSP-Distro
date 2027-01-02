//! What the menus tell the program that plays a game, and what it tells them when it ends.

use std::ffi::OsString;
use std::path::PathBuf;
use std::str::FromStr;
use std::time::Duration;

use crate::idle::Patience;
use crate::power::Off;
use crate::seats::Player;
use crate::zone::Zone;

/// A game to play, with everything about it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Session {
    /// The emulator's id.
    pub emulator: String,
    /// The game's file.
    pub file: PathBuf,
    /// The folder with the game's saves.
    pub saves: PathBuf,
    /// The full name of the version, which its saves are named after.
    pub version: String,
    /// The game's name to show.
    pub title: String,
    /// The save state to go on from.
    pub state: Option<PathBuf>,
    /// It waits in the pause menu until the user goes on.
    pub begins_paused: bool,
    /// The number of the disc, from 1.
    pub disc: u8,
    /// How many discs the game has.
    pub discs: u8,
    /// Width of the picture divided by its height, in thousandths, if the emulator does not say.
    pub shape: u32,
    /// What happens after a while when the game is paused.
    pub patience: Patience,
    /// Where the user is.
    pub zone: Zone,
    /// Who has something to play with.
    pub players: Vec<Player>,
    /// The speedrun to watch. Then nobody plays, and nothing is loaded or saved.
    pub movie: Option<PathBuf>,
}

/// The next argument, if it is text.
fn text(arguments: &mut impl Iterator<Item = OsString>) -> Option<String> {
    arguments.next()?.into_string().ok()
}

/// The next argument, if it is a number of this size.
fn number<T: FromStr>(arguments: &mut impl Iterator<Item = OsString>) -> Option<T> {
    text(arguments)?.parse().ok()
}

/// The next argument, if there is one: a path, or nothing if it is empty.
fn path(arguments: &mut impl Iterator<Item = OsString>) -> Option<Option<PathBuf>> {
    let path = PathBuf::from(arguments.next()?);
    Some(Some(path).filter(|path| !path.as_os_str().is_empty()))
}

impl Session {
    /// The arguments for the program.
    #[must_use]
    pub fn to_arguments(&self) -> [OsString; 15] {
        let state = self.state.clone().unwrap_or_default();
        let players = self.players.iter();
        let players: Vec<_> = players.map(|player| player.number().to_string()).collect();
        [
            self.emulator.clone().into(),
            self.file.clone().into(),
            self.saves.clone().into(),
            self.version.clone().into(),
            self.title.clone().into(),
            state.into(),
            u8::from(self.begins_paused).to_string().into(),
            self.disc.to_string().into(),
            self.discs.to_string().into(),
            self.shape.to_string().into(),
            self.patience.rest.as_secs().to_string().into(),
            self.patience.sleep.as_secs().to_string().into(),
            self.zone.name().into(),
            players.join(" ").into(),
            self.movie.clone().unwrap_or_default().into(),
        ]
    }

    /// From the arguments of the program. `None` if they are not [`Self::to_arguments`].
    #[must_use]
    pub fn from_arguments(arguments: Vec<OsString>) -> Option<Self> {
        let mut arguments = arguments.into_iter();
        let next = &mut arguments;
        // In the order they were given.
        let emulator = text(next)?;
        let (file, saves): (PathBuf, PathBuf) = (next.next()?.into(), next.next()?.into());
        let (version, title) = (text(next)?, text(next)?);
        let state = path(next)?;
        let session = Self {
            emulator,
            file,
            saves,
            version,
            title,
            state,
            begins_paused: number::<u8>(next)? != 0,
            disc: number(next)?,
            discs: number(next)?,
            shape: number(next)?,
            patience: Patience {
                rest: Duration::from_secs(number(next)?),
                sleep: Duration::from_secs(number(next)?),
            },
            zone: Zone::named(&text(next)?)?,
            players: text(next)?.split(' ').filter_map(Player::named).collect(),
            movie: path(next)?,
        };
        arguments.next().is_none().then_some(session)
    }
}

/// What became of the last save state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Saved {
    /// It is on the card.
    Yes,
    /// It could not be made or written.
    No,
    /// There is none, as nobody played.
    Nothing,
}

impl Saved {
    /// Said while the handheld switches off.
    #[must_use]
    pub fn text(self, game: &str) -> String {
        match self {
            Self::Yes => format!("Your place in {game} is saved."),
            Self::No => format!("Your place in {game} could not be saved."),
            Self::Nothing => String::new(),
        }
    }
}

/// How a game was left.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Left {
    /// The user goes back to the menus, or someone else switches the handheld off.
    ToMenus,
    /// The user goes on from a save on another disc: [`crate::saves::take_chosen`] knows which.
    ToSave,
    /// The user wants the handheld to switch off like this.
    ToSwitchOff(Off, Saved),
}

impl Left {
    const ALL: [Self; 8] = [
        Self::ToMenus,
        Self::ToSave,
        Self::ToSwitchOff(Off::Hibernate, Saved::Yes),
        Self::ToSwitchOff(Off::Hibernate, Saved::No),
        Self::ToSwitchOff(Off::ShutDown, Saved::Yes),
        Self::ToSwitchOff(Off::ShutDown, Saved::No),
        Self::ToSwitchOff(Off::Hibernate, Saved::Nothing),
        Self::ToSwitchOff(Off::ShutDown, Saved::Nothing),
    ];

    /// The number the program ends with. Others mean that something went wrong.
    #[must_use]
    pub fn code(self) -> u8 {
        match self {
            Self::ToMenus => 0,
            Self::ToSwitchOff(Off::Hibernate, Saved::Yes) => 6,
            Self::ToSwitchOff(Off::Hibernate, Saved::No) => 7,
            Self::ToSwitchOff(Off::ShutDown, Saved::Yes) => 8,
            Self::ToSwitchOff(Off::ShutDown, Saved::No) => 9,
            Self::ToSave => 10,
            Self::ToSwitchOff(Off::Hibernate, Saved::Nothing) => 11,
            Self::ToSwitchOff(Off::ShutDown, Saved::Nothing) => 12,
        }
    }

    /// What such a number means.
    #[must_use]
    pub fn from_code(code: i32) -> Option<Self> {
        let mut all = Self::ALL.into_iter();
        all.find(|left| i32::from(left.code()) == code)
    }
}

/// Why a game did not start.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Failure {
    /// The emulator is not there or does not start.
    NoEmulator,
    /// The emulator does not take the game.
    NotAccepted,
    /// The game's saves are there but cannot be read, so playing on would replace them.
    SaveUnreadable,
    /// The speedrun is damaged, or of a kind that we do not know.
    MovieRefused,
    /// The speedrun is for another version of the game.
    MovieForOther,
}

impl Failure {
    /// The number the program ends with. 1 and 101 are what it ends with when something else is wrong.
    #[must_use]
    pub const fn code(self) -> u8 {
        match self {
            Self::NoEmulator => 3,
            Self::NotAccepted => 4,
            Self::SaveUnreadable => 5,
            Self::MovieRefused => 13,
            Self::MovieForOther => 14,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_way_to_leave_has_its_own_number() {
        for left in Left::ALL {
            assert_eq!(Left::from_code(left.code().into()), Some(left));
        }
        for failure in [
            Failure::NoEmulator,
            Failure::NotAccepted,
            Failure::SaveUnreadable,
            Failure::MovieRefused,
            Failure::MovieForOther,
        ] {
            assert_eq!(Left::from_code(failure.code().into()), None);
        }
    }

    #[test]
    fn a_session_survives_the_trip_through_the_arguments() {
        let mut session = Session {
            emulator: "gambatte".to_owned(),
            file: "/games/cache/gb/A Game/1/A Game.gb".into(),
            saves: "/games/saves/gb/A Game".into(),
            version: "A Game (U) [!]".to_owned(),
            title: "Pokémon".to_owned(),
            state: None,
            begins_paused: false,
            disc: 2,
            discs: 3,
            shape: 1111,
            patience: Patience {
                rest: Duration::from_secs(120),
                sleep: Duration::from_secs(600),
            },
            zone: Zone::named("Asia/Tokyo").unwrap(),
            players: vec![Player::One, Player::Three],
            movie: None,
        };
        let there = |session: &Session| Session::from_arguments(session.to_arguments().to_vec());
        assert_eq!(there(&session).as_ref(), Some(&session));
        session.state = Some("/a state".into());
        session.movie = Some("/a movie".into());
        session.begins_paused = true;
        assert_eq!(there(&session).as_ref(), Some(&session));
        assert_eq!(Session::from_arguments(vec!["gambatte".into()]), None);
    }
}
