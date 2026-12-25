//! Which games are unpacked: `cache/CONSOLE/GAME/` has a folder for each disc, from 1 up, and `.version`.

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::{Path, PathBuf};

use super::{Game, GameId, Library, Source};
use crate::consoles::{CONSOLES, Console, has_ending};
use crate::drive::Drive;
use crate::limits::DISC_MAX_NUMBER;

/// The file with the name of the unpacked version.
pub const VERSION_FILE: &str = ".version";
/// If a disc is several files, the emulator opens the first of these.
const OPENED_FIRST: [&str; 5] = ["cue", "ccd", "chd", "pbp", "iso"];

/// What is unpacked of a game.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unpacked {
    /// The place of the version in the game's list.
    pub version: usize,
    /// The bytes each disc takes, by its number from 1.
    pub discs: BTreeMap<u8, u64>,
}

impl Unpacked {
    /// These discs of a version, each with its size.
    pub fn new(version: usize, discs: impl IntoIterator<Item = (u8, u64)>) -> Self {
        let discs = discs.into_iter().collect();
        Self { version, discs }
    }

    /// The bytes it takes.
    #[must_use]
    pub fn size(&self) -> u64 {
        let sizes = self.discs.values();
        sizes.fold(0, |sum, size| sum.saturating_add(*size))
    }

    /// Whether this disc of this version is there.
    #[must_use]
    pub fn has(&self, version: usize, disc: u8) -> bool {
        self.version == version && self.discs.contains_key(&disc)
    }
}

/// Every unpacked game that the library knows.
pub type UnpackedGames = HashMap<GameId, Unpacked>;

/// Looks at what is unpacked.
#[must_use]
pub fn look(drive: &Drive, library: &Library) -> UnpackedGames {
    let consoles = CONSOLES.iter();
    consoles
        .flat_map(|console| folders_in(&drive.unpacked().join(console.id), console))
        .filter_map(|(id, folder)| {
            let game = library.game(&id)?;
            Some((game.id.clone(), look_at(game, &folder)?))
        })
        .collect()
}

fn folders_in(folder: &Path, console: &Console) -> Vec<(GameId, PathBuf)> {
    let entries = fs::read_dir(folder).into_iter().flatten().flatten();
    entries
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            let id = GameId(format!("{}/{name}", console.id));
            (!name.starts_with('.')).then(|| (id, entry.path()))
        })
        .collect()
}

fn look_at(game: &Game, folder: &Path) -> Option<Unpacked> {
    let name = fs::read_to_string(folder.join(VERSION_FILE)).ok()?;
    let version = game.version_named(&name)?;
    let count = u8::try_from(game.versions.get(version)?.discs.len()).unwrap_or(DISC_MAX_NUMBER);
    let sizes =
        (1..=count).filter_map(|disc| Some((disc, size_of(&folder.join(disc.to_string()))?)));
    let unpacked = Unpacked::new(version, sizes);
    (!unpacked.discs.is_empty()).then_some(unpacked)
}

/// The bytes of a disc's files, or `None` if it is not there.
fn size_of(folder: &Path) -> Option<u64> {
    let files = fs::read_dir(folder).ok()?.flatten();
    let sizes = files.filter_map(|file| file.metadata().ok().map(|about| about.len()));
    Some(sizes.fold(0, u64::saturating_add))
}

/// The file to give to an emulator, if the disc is there.
#[must_use]
pub fn launch_file(
    drive: &Drive,
    (game, console): (&GameId, &Console),
    source: &Source,
    disc: u8,
) -> Option<PathBuf> {
    if source.member.is_none() {
        return Some(drive.file(&source.path)).filter(|path| path.is_file());
    }
    let folder = drive.unpacked_game(game).join(disc.to_string());
    let names = fs::read_dir(&folder).ok()?.flatten();
    let names = names.filter_map(|entry| entry.file_name().into_string().ok());
    let mut games: Vec<_> = names
        .filter(|name| !name.starts_with('.') && console.has_game_ending(name))
        .collect();
    games.sort_unstable();
    let order = |name: &String| {
        let mut endings = OPENED_FIRST.iter();
        endings
            .position(|ending| has_ending(name, &[ending]))
            .unwrap_or(OPENED_FIRST.len())
    };
    Some(folder.join(games.into_iter().min_by_key(order)?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::remove_folder;
    use crate::library::build::build;
    use crate::library::index;
    use crate::test_folder::test_folder;

    #[test]
    fn only_complete_games_the_library_knows_are_ready() {
        let folder = test_folder("unpacked");
        let index = "library 1\n\
            F\tpsx\t1\t1\troms/psx/Trip.7z\n\
            M\t1\t1\t0\tTrip (USA) (Disc 1).cue\n\
            M\t1\t1\t0\tTrip (USA) (Disc 2).cue\n";
        let library = build(index::parse(index));
        let drive = Drive::in_folder(folder.clone());
        let make = |path: &str, text: &str| {
            let path = folder.join("cache/psx").join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        };
        make("Trip/2/Trip.bin", "12345");
        make("Trip/2/Trip.cue", "123");
        make("Unknown/1/file", "1");
        assert!(look(&drive, &library).is_empty(), "no version is named");
        make("Trip/.version", "Trip (USA)");
        let ready = look(&drive, &library);
        assert_eq!(ready.len(), 1);
        let trip = &library.games()[0];
        assert_eq!(ready[&trip.id], Unpacked::new(0, [(2, 8)]));
        let disc = |number: u8| {
            let source = &trip.versions[0].discs[usize::from(number) - 1];
            launch_file(&drive, (&trip.id, trip.console), source, number)
        };
        assert_eq!(disc(1), None);
        assert!(disc(2).unwrap().ends_with("cache/psx/Trip/2/Trip.cue"));
        remove_folder(&folder).unwrap();
    }
}
