//! Save states as files: the size of the state in four bytes, lowest first, then the state packed by gzip. The number
//! and the picture come from `saves`.

use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use flate2::Compression;
use flate2::read::GzDecoder;
use flate2::write::GzEncoder;

use super::session::Session;
use crate::draw::picture::Picture;
use crate::files;
use crate::limits::EMULATOR_STATE_MAX_SIZE;
use crate::saves::{self, SaveName, SaveReason, SaveState};

/// Which game's saves, and what goes into their names.
#[derive(Clone, Debug)]
pub struct Place {
    /// The folder with the game's saves.
    pub folder: PathBuf,
    /// The full name of the version.
    pub version: String,
    /// The emulator's id.
    pub emulator: String,
    /// The number of the disc.
    pub disc: u8,
}

/// Why and when a state is saved.
#[derive(Clone, Copy, Debug)]
pub struct Occasion<'a> {
    /// Why.
    pub reason: SaveReason,
    /// When, in seconds since 1970.
    pub time: u64,
    /// The file of a save that stays, although this one would take its place: the user goes on from it.
    pub spared: Option<&'a Path>,
}

/// Unpacks the content of a state's file. `None` if it is damaged.
#[must_use]
pub fn parse_state(file: &[u8]) -> Option<Vec<u8>> {
    let (size, packed) = file.split_first_chunk()?;
    let size = usize::try_from(u32::from_le_bytes(*size)).ok()?;
    if size > EMULATOR_STATE_MAX_SIZE {
        return None;
    }
    let mut state = Vec::new();
    // One more than there should be, to see whether there is more.
    let limit = u64::try_from(size.saturating_add(1)).ok()?;
    let mut unpacked = GzDecoder::new(packed).take(limit);
    unpacked.read_to_end(&mut state).ok()?;
    (state.len() == size).then_some(state)
}

fn pack(state: &[u8], file: &mut dyn Write) -> io::Result<()> {
    let size = u32::try_from(state.len()).map_err(io::Error::other)?;
    file.write_all(&size.to_le_bytes())?;
    // The smallest file takes several times as long, and the user is waiting.
    let mut packer = GzEncoder::new(file, Compression::fast());
    packer.write_all(state)?;
    packer.finish()?;
    Ok(())
}

impl Place {
    /// Where the saves of a game are.
    #[must_use]
    pub fn of(session: &Session) -> Self {
        Self {
            folder: session.saves.clone(),
            version: session.version.clone(),
            emulator: session.emulator.clone(),
            disc: session.disc,
        }
    }

    /// The save states that load in this emulator and version, on whatever disc, newest first.
    #[must_use]
    pub fn states(&self) -> Vec<SaveState> {
        let mut states = saves::look_at(&self.folder);
        states
            .retain(|state| state.version == self.version && state.name.emulator == self.emulator);
        states
    }

    /// Writes a save state with its picture. One made on leaving takes the place of the last such one.
    ///
    /// # Errors
    ///
    /// When the drive does not take it. Every other save is as it was.
    pub fn keep(
        &self,
        state: &[u8],
        picture: Option<&Picture>,
        Occasion {
            reason,
            time,
            spared,
        }: Occasion<'_>,
    ) -> io::Result<SaveState> {
        let folder = saves::folder(&self.folder, &self.version);
        fs::create_dir_all(&folder)?;
        let name = SaveName {
            number: saves::next_number(&folder)?,
            disc: self.disc,
            time,
            emulator: self.emulator.clone(),
            reason,
        };
        let made = SaveState {
            path: folder.join(name.file_name()),
            version: self.version.clone(),
            name,
        };
        let result = write(&made, state, picture);
        if result.is_err() {
            // A picture without its state is no use.
            let _ = fs::remove_file(made.picture());
        } else if reason == SaveReason::Left {
            self.remove_older(&made, spared);
        }
        result.map(|()| made)
    }

    fn remove_older(&self, newest: &SaveState, spared: Option<&Path>) {
        let states = saves::look_at(&self.folder).into_iter();
        let older = states.filter(|state| {
            state.name.reason == SaveReason::Left
                && state.version == self.version
                && state.name.emulator == self.emulator
                && state.name.number < newest.name.number
                && Some(&*state.path) != spared
        });
        for state in older {
            for path in [&state.path, &state.picture()] {
                // If it stays, it is one more to choose from.
                let _ = fs::remove_file(path);
            }
        }
    }

    /// The file for what a cartridge or memory card keeps.
    #[must_use]
    pub fn memory(&self, ending: &str) -> PathBuf {
        self.folder.join(format!("{}.{ending}", self.version))
    }
}

/// The picture first: a state without one could not be told from others.
fn write(made: &SaveState, state: &[u8], picture: Option<&Picture>) -> io::Result<()> {
    if let Some(picture) = picture {
        files::replace(&made.picture(), |file| picture.write_jpeg(file))?;
    }
    files::replace(&made.path, |file| pack(state, file))
}

/// Reads a state from its file.
///
/// # Errors
///
/// When it cannot be read, or is damaged.
pub fn load(path: &Path) -> io::Result<Vec<u8>> {
    parse_state(&fs::read(path)?).ok_or_else(|| io::ErrorKind::InvalidData.into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::remove_folder;
    use crate::test_folder::test_folder;

    #[test]
    fn a_damaged_state_is_refused() {
        let mut file = Vec::new();
        pack(b"where the game was", &mut file).unwrap();
        assert_eq!(parse_state(&file).unwrap(), b"where the game was");
        assert_eq!(parse_state(&file[..file.len() - 9]), None);
        assert_eq!(parse_state(&[0, 0]), None);
        for size in [[17, 0, 0, 0], [19, 0, 0, 0], [255; 4]] {
            file[..4].copy_from_slice(&size);
            assert_eq!(parse_state(&file), None, "{size:?}");
        }
    }

    const fn occasion(reason: SaveReason) -> Occasion<'static> {
        Occasion {
            reason,
            time: 5,
            spared: None,
        }
    }

    fn place(folder: &Path) -> Place {
        Place {
            folder: folder.to_owned(),
            version: "A (U)".to_owned(),
            emulator: "mgba".to_owned(),
            disc: 1,
        }
    }

    fn keep(place: &Place, reason: SaveReason) -> SaveState {
        let picture = Picture::new(2, vec![[9; 4]; 4]).unwrap();
        place
            .keep(b"state", Some(&picture), occasion(reason))
            .unwrap()
    }

    fn numbers(place: &Place) -> Vec<u32> {
        let states = place.states().into_iter();
        states.map(|state| state.name.number).collect()
    }

    #[test]
    fn leaving_replaces_only_the_last_save_that_leaving_made() {
        let folder = test_folder("states");
        let place = place(&folder);
        let other = Place {
            emulator: "gambatte".to_owned(),
            ..place.clone()
        };
        keep(&other, SaveReason::Left);
        keep(&place, SaveReason::Asked);
        keep(&place, SaveReason::Left);
        let last = keep(&place, SaveReason::Left);
        assert_eq!((numbers(&place), numbers(&other)), (vec![4, 2], vec![1]));
        assert_eq!(load(&last.path).unwrap(), b"state");
        assert!(last.picture().exists());
        let files = fs::read_dir(saves::folder(&folder, "A (U)")).unwrap();
        assert_eq!(files.count(), 6);
        remove_folder(&folder).unwrap();
    }

    #[test]
    fn a_save_the_user_goes_on_from_stays_whatever_disc_it_is_on() {
        let folder = test_folder("spared-states");
        let place = place(&folder);
        let chosen = keep(&place, SaveReason::Left);
        let on_another_disc = Place { disc: 2, ..place };
        let occasion = Occasion {
            spared: Some(&chosen.path),
            ..occasion(SaveReason::Left)
        };
        on_another_disc.keep(b"state", None, occasion).unwrap();
        assert_eq!(numbers(&on_another_disc), [2, 1]);
        remove_folder(&folder).unwrap();
    }

    #[test]
    fn a_state_that_cannot_be_written_leaves_nothing() {
        let folder = test_folder("no-states");
        let place = place(&folder);
        fs::write(folder.join("states"), "in the way").unwrap();
        assert!(place.keep(b"", None, occasion(SaveReason::Asked)).is_err());
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 1);
        remove_folder(&folder).unwrap();
    }
}
