//! The games on the drive.

use std::collections::HashMap;
use std::fmt;
use std::ops::Range;

pub mod build;
pub mod choice;
pub mod index;
pub mod scan;
pub mod unpacked;

use crate::consoles::Console;
use crate::names::Traits;
use index::Member;

/// Names a game for good, also in the folders on the drive: `gb/Test Card`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct GameId(String);

impl GameId {
    /// The id that settings or a folder give. It may belong to no game.
    #[must_use]
    pub fn new(text: &str) -> Self {
        Self(text.to_owned())
    }

    /// The id as text: the console's id, a slash, and the game's folder.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for GameId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

/// The letter a game is listed under.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Initial {
    /// Numbers, signs and other alphabets.
    Other,
    /// A capital letter from A to Z.
    Letter(char),
}

impl Initial {
    /// How it is shown.
    #[must_use]
    pub const fn letter(self) -> char {
        match self {
            Self::Other => '#',
            Self::Letter(letter) => letter,
        }
    }

    /// The one that is shown like this.
    #[must_use]
    pub fn from_letter(letter: char) -> Option<Self> {
        let is_letter = letter.is_ascii_uppercase();
        (letter == '#' || is_letter).then_some(if is_letter {
            Self::Letter(letter)
        } else {
            Self::Other
        })
    }

    /// The letter that games with this title are listed under.
    pub(crate) fn of(title: &str) -> Self {
        let letter = title.trim_start_matches(|sign| " '\"!?.,-+&#*$@".contains(sign));
        let letter = letter
            .chars()
            .next()
            .map(|first| first.to_ascii_uppercase());
        letter
            .filter(char::is_ascii_uppercase)
            .map_or(Self::Other, Self::Letter)
    }
}

/// Where one disc or cartridge comes from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Source {
    /// The file's path on the drive.
    pub path: String,
    /// The file's size.
    pub file_size: u64,
    /// The game inside it, if the file is an archive.
    pub member: Option<Member>,
    /// The path on the drive of the speedrun beside it, if there is one.
    pub movie: Option<String>,
}

/// One version of a game.
#[derive(Clone, Debug, PartialEq)]
pub struct Version {
    /// Its name with all tags, as a folder can be called.
    pub name: String,
    /// What its tags say.
    pub traits: Traits,
    /// Its discs in order; a cartridge is one.
    pub discs: Vec<Source>,
}

/// A game.
#[derive(Clone, Debug, PartialEq)]
pub struct Game {
    /// Its name in settings and folders.
    pub id: GameId,
    /// Its name to show.
    pub title: String,
    /// The letter it is listed under.
    pub initial: Initial,
    /// What it was made for.
    pub console: &'static Console,
    /// Every version, at least one, in the order of their names.
    pub versions: Vec<Version>,
}

impl Game {
    /// The place of the version with this name.
    #[must_use]
    pub fn version_named(&self, name: &str) -> Option<usize> {
        let version = self
            .versions
            .binary_search_by(|version| (*version.name).cmp(name));
        version.ok()
    }
}

/// Every game, by console and then by title.
#[derive(Clone, Debug, Default)]
pub struct Library {
    games: Vec<Game>,
    /// Of each game, for [`Self::searchable`].
    titles: Vec<String>,
    /// Without regard to capitals, as folders on the drive are.
    places: HashMap<String, usize>,
    /// Which of the games belong to a console, by its id.
    consoles: HashMap<&'static str, Range<usize>>,
}

impl Library {
    /// Takes each game with its title for searches, in order.
    fn new(games: Vec<(Game, String)>) -> Self {
        let (games, titles): (Vec<_>, Vec<_>) = games.into_iter().unzip();
        let lower = |(place, game): (usize, &Game)| (game.id.0.to_lowercase(), place);
        // From the end, so that the first of two with the same name is kept.
        let places = games.iter().enumerate().rev().map(lower).collect();
        let mut consoles = HashMap::new();
        let mut start = 0_usize;
        for same in games.chunk_by(|one, other| one.console.id == other.console.id) {
            let end = start.saturating_add(same.len());
            consoles.extend(same.first().map(|game| (game.console.id, start..end)));
            start = end;
        }
        Self {
            games,
            titles,
            places,
            consoles,
        }
    }

    /// Every game.
    #[must_use]
    pub fn games(&self) -> &[Game] {
        &self.games
    }

    /// The games of one console.
    #[must_use]
    pub fn of_console(&self, console: &Console) -> &[Game] {
        self.games.get(self.places_of(console)).unwrap_or_default()
    }

    /// Where the games of one console are among [`Self::games`].
    #[must_use]
    pub fn places_of(&self, console: &Console) -> Range<usize> {
        self.consoles.get(console.id).cloned().unwrap_or_default()
    }

    /// Every game with its title in the letters of a search ([`crate::text::plain`]), with a space on either side.
    pub fn searchable(&self) -> impl Iterator<Item = (&Game, &str)> {
        self.games
            .iter()
            .zip(self.titles.iter().map(String::as_str))
    }

    /// Where the game with this id is among [`Self::games`].
    #[must_use]
    pub fn place(&self, id: &GameId) -> Option<usize> {
        self.places.get(&id.0.to_lowercase()).copied()
    }

    /// The game with this id.
    #[must_use]
    pub fn game(&self, id: &GameId) -> Option<&Game> {
        self.games.get(self.place(id)?)
    }
}
