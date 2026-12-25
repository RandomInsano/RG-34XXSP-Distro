//! The games on the drive.

use std::collections::HashMap;
use std::fmt;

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
    fn of(title: &str) -> Self {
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
    /// Every version, at least one.
    pub versions: Vec<Version>,
}

impl Game {
    /// The place of the version with this name.
    #[must_use]
    pub fn version_named(&self, name: &str) -> Option<usize> {
        self.versions
            .iter()
            .position(|version| version.name == name)
    }
}

/// Every game, by console and then by title.
#[derive(Clone, Debug, Default)]
pub struct Library {
    games: Vec<Game>,
    /// Without regard to capitals, as folders on the drive are.
    places: HashMap<String, usize>,
}

impl Library {
    fn new(games: Vec<Game>) -> Self {
        let lower = |(place, game): (usize, &Game)| (game.id.0.to_lowercase(), place);
        // From the end, so that the first of two with the same name is kept.
        let places = games.iter().enumerate().rev().map(lower).collect();
        Self { games, places }
    }

    /// Every game.
    #[must_use]
    pub fn games(&self) -> &[Game] {
        &self.games
    }

    /// The games of one console.
    pub fn of_console(&self, console: &Console) -> impl Iterator<Item = &Game> {
        self.games
            .iter()
            .filter(move |game| game.console == console)
    }

    /// The game with this id.
    #[must_use]
    pub fn game(&self, id: &GameId) -> Option<&Game> {
        let place = self.places.get(&id.0.to_lowercase())?;
        self.games.get(*place)
    }
}
