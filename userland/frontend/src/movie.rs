//! Speedruns as files: the SMV format of Snes9x, which holds the buttons of every picture from switching the console on.
//! Numbers are little-endian. Only one player's buttons are read, as most speedruns have no more.

use std::fs::File;
use std::io::{self, Read};
use std::path::Path;

use crate::key::Key;
use crate::limits::MOVIE_MAX_SIZE;

const MAGIC: &[u8] = b"SMV\x1a";
/// Of Snes9x 1.43, and of 1.51 and later.
const VERSIONS: [u32; 3] = [1, 4, 5];
const PICTURES: usize = 16;
/// A bit for each player.
const PLAYERS: usize = 20;
const OPTIONS: usize = 21;
const FROM_THE_START: u8 = 1;
const SYNC: usize = 23;
const KNOWS_THE_GAME: u8 = 0x40;
const MEMORY_START: usize = 24;
const BUTTONS_START: usize = 28;
/// Where the game's checksum is, counted back from the memory.
const CHECKSUM: usize = 27;
/// In place of buttons: the console's reset button.
const RESET: u16 = 0xffff;

/// The button of each bit.
const BUTTONS: [(u16, Key); 12] = [
    (0x8000, Key::B),
    (0x4000, Key::Y),
    (0x2000, Key::Select),
    (0x1000, Key::Start),
    (0x800, Key::Up),
    (0x400, Key::Down),
    (0x200, Key::Left),
    (0x100, Key::Right),
    (0x80, Key::A),
    (0x40, Key::X),
    (0x20, Key::L1),
    (0x10, Key::R1),
];

/// The buttons of a speedrun.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Movie {
    /// The checksum (CRC-32) of the game it was recorded with, if it says so.
    pub game: Option<u32>,
    /// For each picture, a bit for each of [`BUTTONS`].
    presses: Vec<u16>,
}

fn bytes<const COUNT: usize>(file: &[u8], start: usize) -> Option<[u8; COUNT]> {
    file.get(start..)?.first_chunk().copied()
}

fn number(file: &[u8], start: usize) -> Option<u32> {
    bytes(file, start).map(u32::from_le_bytes)
}

fn place(file: &[u8], start: usize) -> Option<usize> {
    usize::try_from(number(file, start)?).ok()
}

/// Reads a speedrun. `None` if it is damaged, or of a kind that cannot be shown.
#[must_use]
pub fn parse(file: &[u8]) -> Option<Movie> {
    let is_known = file.starts_with(MAGIC) && VERSIONS.contains(&number(file, 4)?);
    let is_from_start = file.get(OPTIONS)? & FROM_THE_START != 0;
    if !is_known || !is_from_start || *file.get(PLAYERS)? != 1 {
        return None;
    }
    let knows_game = file.get(SYNC)? & KNOWS_THE_GAME != 0;
    let checksum = place(file, MEMORY_START)?.checked_sub(CHECKSUM);
    let checksum = checksum.filter(|_| knows_game);
    let (pairs, _) = file.get(place(file, BUTTONS_START)?..)?.as_chunks();
    let pairs = pairs.iter().take(place(file, PICTURES)?);
    let presses: Vec<_> = pairs.map(|pair| u16::from_le_bytes(*pair)).collect();
    let is_whole = !presses.is_empty() && !presses.contains(&RESET);
    is_whole.then(|| Movie {
        game: checksum.and_then(|start| number(file, start)),
        presses,
    })
}

/// Reads a speedrun from the card. `None` if [`parse`] does not take it.
///
/// # Errors
///
/// When the file cannot be read.
pub fn load(path: &Path) -> io::Result<Option<Movie>> {
    let mut content = Vec::new();
    // One more than there may be, to see whether there is more.
    let limit = MOVIE_MAX_SIZE.saturating_add(1);
    let size = File::open(path)?.take(limit).read_to_end(&mut content)?;
    let is_small = u64::try_from(size).is_ok_and(|size| size <= MOVIE_MAX_SIZE);
    Ok(parse(&content).filter(|_| is_small))
}

impl Movie {
    /// Puts what is held for this picture, from 0, into the list. Nothing is after the end.
    pub fn hold(&self, picture: usize, held: &mut Vec<Key>) {
        let bits = self.presses.get(picture).copied().unwrap_or_default();
        held.clear();
        let buttons = BUTTONS.iter().filter(|(bit, _)| bits & bit != 0);
        held.extend(buttons.map(|(_, key)| *key));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A movie with these buttons, as Snes9x 1.43 writes them.
    fn file(presses: &[u16]) -> Vec<u8> {
        let mut file = b"SMV\x1a\x01\0\0\0".to_vec();
        file.extend([0; 8]);
        file.extend(u32::try_from(presses.len()).unwrap().to_le_bytes());
        file.extend([1, 1, 1, 0x57]);
        file.extend(62_u32.to_le_bytes());
        file.extend(64_u32.to_le_bytes());
        file.extend([0, 0, 0, 1, 2, 3, 4]);
        file.resize(64, 0);
        file.extend(presses.iter().flat_map(|bits| bits.to_le_bytes()));
        file
    }

    fn held(movie: &Movie, picture: usize) -> Vec<Key> {
        let mut held = vec![Key::Menu];
        movie.hold(picture, &mut held);
        held
    }

    #[test]
    fn every_picture_has_its_buttons() {
        let movie = parse(&file(&[0, 0x8100, 0x10])).unwrap();
        assert_eq!(movie.game, Some(0x0403_0201));
        assert_eq!(held(&movie, 0), []);
        assert_eq!(held(&movie, 1), [Key::B, Key::Right]);
        assert_eq!(held(&movie, 2), [Key::R1]);
        assert_eq!(held(&movie, 3), []);
    }

    #[test]
    fn what_comes_after_the_last_picture_does_not_count() {
        let mut long = file(&[0x80]);
        long.extend([0xff, 0xff]);
        assert!(parse(&long).is_some());
    }

    #[test]
    fn a_game_that_is_not_named_is_not_made_up() {
        let mut file = file(&[0]);
        file[SYNC] = 0;
        assert_eq!(parse(&file).unwrap().game, None);
    }

    #[test]
    fn other_kinds_and_damaged_files_are_refused() {
        let good = file(&[0, 1]);
        for (at, value) in [(0, 0), (4, 9), (PLAYERS, 3), (OPTIONS, 0), (31, 0xff)] {
            let mut bad = good.clone();
            bad[at] = value;
            assert_eq!(parse(&bad), None, "byte {at}");
        }
        assert_eq!(parse(&good[..64]), None);
        assert_eq!(parse(&good[..20]), None);
        assert_eq!(parse(&file(&[0, RESET])), None);
    }
}
