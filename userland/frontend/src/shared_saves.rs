//! Nintendo 64 games once kept their own saves in one folder, `saves/n64/`. This brings a game's along to the folder it
//! has now. The names are those that Mupen64Plus gives them.

use std::fs::{self, File};
use std::io;
use std::path::Path;

use crate::files;

/// How many letters of a game's checksum are in the names of its saves.
const SUM_LETTERS: usize = 8;

/// What Mupen64Plus knows a game by.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cartridge {
    /// Its name in the list of known games.
    pub name: String,
    /// Its MD5 checksum in hexadecimal.
    pub sum: String,
}

impl Cartridge {
    /// Whether this is the name of one of the game's saves: `NAME-SUM.ENDING`, or `NAME.ENDING` from old versions.
    fn owns(&self, file_name: &str) -> bool {
        let Some((stem, _)) = file_name.rsplit_once('.') else {
            return false;
        };
        let sum = self.sum.get(..SUM_LETTERS);
        let is_ours = |(_, end): (&str, &str)| Some(end) == sum;
        stem.rsplit_once('-').is_some_and(is_ours) || (!stem.is_empty() && stem == self.name)
    }
}

/// Copies the game's saves from the folder that games shared to its own. What is there already stays: it is newer. So do
/// the files in the shared folder.
///
/// # Errors
///
/// When one of them cannot be copied. The game must not start then: it would begin a new save, which would stay.
pub fn bring(shared: &Path, own: &Path, game: &Cartridge) -> io::Result<()> {
    fs::create_dir_all(own)?;
    for entry in fs::read_dir(shared)? {
        let entry = entry?;
        let name = entry.file_name();
        let is_ours = name.to_str().is_some_and(|name| game.owns(name));
        let to = own.join(&name);
        if is_ours && entry.file_type()?.is_file() && !to.try_exists()? {
            let mut from = File::open(entry.path())?;
            files::replace(&to, |file| io::copy(&mut from, file).map(drop))?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_folder::test_folder;

    fn pilot() -> Cartridge {
        Cartridge {
            name: "Pilot (U) [!]".to_owned(),
            sum: "0123ABCD456789EF0123ABCD456789EF".to_owned(),
        }
    }

    #[test]
    fn saves_are_known_by_checksum_or_old_name() {
        for name in [
            "Pilot (U) [!]-0123ABCD.eep",
            "unknown-0123ABCD.mpk",
            "Pilot (U) [!].sra",
        ] {
            assert!(pilot().owns(name), "{name}");
        }
        for name in [
            "Pilot (U) [!]-99999999.eep",
            "Pilot 2 (U) [!].sra",
            "0123ABCD.eep",
            "Pilot (U) [!]",
            ".eep",
        ] {
            assert!(!pilot().owns(name), "{name}");
        }
        let nameless = Cartridge {
            name: String::new(),
            sum: String::new(),
        };
        assert!(!nameless.owns(".eep") && !nameless.owns("Pilot-.eep"));
    }

    #[test]
    fn saves_are_copied_but_never_over_newer_ones() {
        let shared = test_folder("shared-saves");
        let own = shared.join("Pilot");
        let (first, second) = ("P-0123ABCD.eep", "P-0123ABCD.mpk");
        for name in [first, second, "Other-99999999.eep"] {
            fs::write(shared.join(name), "old").unwrap();
        }
        fs::create_dir(shared.join("Folder-0123ABCD.eep")).unwrap();
        bring(&shared, &own, &pilot()).unwrap();
        assert_eq!(fs::read_dir(&own).unwrap().count(), 2);

        fs::write(own.join(first), "new").unwrap();
        bring(&shared, &own, &pilot()).unwrap();
        assert_eq!(fs::read(own.join(first)).unwrap(), b"new");
        assert_eq!(fs::read(own.join(second)).unwrap(), b"old");
        assert_eq!(fs::read(shared.join(first)).unwrap(), b"old");
        fs::remove_dir_all(shared).unwrap();
    }

    #[test]
    fn a_save_that_cannot_be_copied_is_an_error() {
        let folder = test_folder("no-shared-saves");
        let missing = folder.join("missing");
        assert!(bring(&missing, &folder.join("Game"), &pilot()).is_err());
        fs::remove_dir_all(folder).unwrap();
    }
}
