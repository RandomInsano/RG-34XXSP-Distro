//! Writing to the card so that a power cut leaves either the old file or the new one.

use std::ffi::OsString;
use std::fs::{self, File};
use std::io::{self, ErrorKind, Write};
use std::path::{Path, PathBuf};

/// Where a file is written before it takes its real name.
fn unfinished(path: &Path) -> PathBuf {
    let mut name = OsString::from(path);
    name.push(".part");
    name.into()
}

/// Writes a file by handing `write` the place for its content, flushes it to the card, then gives it its name.
///
/// # Errors
///
/// When any of that fails. The file is as it was before.
pub fn replace(path: &Path, write: impl FnOnce(&mut File) -> io::Result<()>) -> io::Result<()> {
    let part = unfinished(path);
    let result = File::create(&part)
        .and_then(|mut file| write(&mut file).and_then(|()| file.sync_all()))
        .and_then(|()| fs::rename(&part, path));
    if result.is_err() {
        // What is left of it is in the way of nothing, so a second failure changes nothing.
        let _ = fs::remove_file(&part);
    }
    result
}

/// Writes a file in one go. See [`replace`].
///
/// # Errors
///
/// When it cannot be written. The file is as it was before.
pub fn write(path: &Path, content: &[u8]) -> io::Result<()> {
    replace(path, |file| file.write_all(content))
}

/// Reads a file, or gives `None` when there is none. Anything else that goes wrong is an error.
///
/// # Errors
///
/// When there is a file but it cannot be read.
pub fn load(path: &Path) -> io::Result<Option<Vec<u8>>> {
    match fs::read(path) {
        Ok(content) => Ok(Some(content)),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

/// Removes a folder with everything in it, or does nothing if there is none.
///
/// # Errors
///
/// When some of it cannot be removed.
pub fn remove_folder(path: &Path) -> io::Result<()> {
    match fs::remove_dir_all(path) {
        Err(error) if error.kind() != ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_folder::test_folder;

    #[test]
    fn a_failed_write_keeps_the_old_file() {
        let folder = test_folder("failed-write");
        let path = folder.join("settings");
        write(&path, b"old").unwrap();
        let result = replace(&path, |file| {
            file.write_all(b"half")?;
            Err(ErrorKind::StorageFull.into())
        });
        assert!(result.is_err());
        assert_eq!(load(&path).unwrap().unwrap(), b"old");
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 1);
        assert!(load(&folder.join("missing")).unwrap().is_none());
        assert!(load(&folder).is_err());
        remove_folder(&folder).unwrap();
        remove_folder(&folder).unwrap();
    }
}
