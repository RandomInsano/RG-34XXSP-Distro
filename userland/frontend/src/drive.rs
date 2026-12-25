//! The games drive: the part of the card that holds games and saves. A computer can take it away at any moment.

use std::fs::{self, File};
use std::io;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

use crate::library::GameId;

/// The games drive.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Drive {
    root: PathBuf,
    kind: DriveKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DriveKind {
    /// A part of the card, which appears in a folder of the system.
    Card,
    /// An ordinary folder, for tests.
    Folder,
}

impl Drive {
    /// The handheld's own.
    #[must_use]
    pub fn on_card() -> Self {
        Self {
            root: "/games".into(),
            kind: DriveKind::Card,
        }
    }

    /// A folder that stands in for the drive.
    #[must_use]
    pub const fn in_folder(root: PathBuf) -> Self {
        Self {
            root,
            kind: DriveKind::Folder,
        }
    }

    /// Whether the drive is here now. While a computer has it, its place is an empty folder of the system.
    #[must_use]
    pub fn is_here(&self) -> bool {
        let device = |path: &Path| fs::metadata(path).map(|found| found.dev()).ok();
        match (self.kind, device(&self.root)) {
            (_, None) => false,
            (DriveKind::Folder, Some(_)) => true,
            (DriveKind::Card, own) => own != device(Path::new("/")),
        }
    }

    /// Keeps the drive from being taken away for as long as the result lives.
    ///
    /// # Errors
    ///
    /// When it is not here.
    pub fn hold(&self) -> io::Result<File> {
        let held = File::open(&self.root)?;
        if self.is_here() {
            Ok(held)
        } else {
            Err(io::ErrorKind::NotFound.into())
        }
    }

    /// The drive itself.
    #[must_use]
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// A file named by its path on the drive.
    #[must_use]
    pub fn file(&self, path: &str) -> PathBuf {
        self.root.join(path)
    }

    /// The folder with a folder of games for each console.
    #[must_use]
    pub fn games(&self) -> PathBuf {
        self.root.join("roms")
    }

    /// The folder for files from the consoles themselves.
    #[must_use]
    pub fn bios(&self) -> PathBuf {
        self.root.join("bios")
    }

    /// The settings and history.
    #[must_use]
    pub fn settings(&self) -> PathBuf {
        self.root.join("saves/frontend.txt")
    }

    /// The folder for unpacked games.
    #[must_use]
    pub fn unpacked(&self) -> PathBuf {
        self.root.join("cache")
    }

    /// The folder of an unpacked game.
    #[must_use]
    pub fn unpacked_game(&self, game: &GameId) -> PathBuf {
        self.unpacked().join(game.as_str())
    }

    /// The folder with a game's saves.
    #[must_use]
    pub fn saves(&self, game: &GameId) -> PathBuf {
        self.root.join("saves").join(game.as_str())
    }

    /// The folder with box art.
    #[must_use]
    pub fn covers(&self) -> PathBuf {
        self.root.join("covers")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_folder::test_folder;

    #[test]
    fn an_empty_folder_of_the_system_is_not_the_drive() {
        // The root folder is on the same device as itself, like the empty folder is.
        let drive = Drive {
            root: "/".into(),
            kind: DriveKind::Card,
        };
        assert!(!drive.is_here());
        assert!(drive.hold().is_err());
        let folder = test_folder("drive");
        assert!(Drive::in_folder(folder.clone()).is_here());
        assert!(!Drive::in_folder(folder.join("gone")).is_here());
        fs::remove_dir(folder).unwrap();
    }
}
