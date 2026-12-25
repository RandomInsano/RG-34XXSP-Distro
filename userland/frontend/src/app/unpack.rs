//! Unpacks a disc. It goes into `cache/.new` first and moves into place when it is whole, so that a game that is there is
//! always complete, also after a power cut.

use std::fs::{self, File};
use std::io::{self, ErrorKind, Write};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use crate::archive::{ArchiveError, ListedFile, Receiver, base_name, extract};
use crate::drive::Drive;
use crate::files;
use crate::library::unpacked::VERSION_FILE;
use crate::menu::request::{Task, Trouble};

/// Between two messages about how far it is.
const REPORT: Duration = Duration::from_millis(100);

/// Told how many bytes were unpacked so far.
pub(super) type Report<'a> = &'a mut dyn FnMut(u64);

/// Unpacks a disc and puts it in its place.
pub(super) fn unpack(
    drive: &Drive,
    task: &Task,
    stop: &AtomicBool,
    report: Report<'_>,
) -> Result<(), Trouble> {
    let _held = drive.hold().map_err(|_| Trouble::CannotWrite)?;
    let new = drive.unpacked().join(".new").join(task.job.0.to_string());
    let _ = files::remove_folder(&new);
    let result = unpack_into(&new, drive, task, stop, report)
        .and_then(|()| put_in_place(&new, drive, task).map_err(|error| trouble(&error)));
    let _ = files::remove_folder(&new);
    result
}

fn trouble(error: &io::Error) -> Trouble {
    if error.kind() == ErrorKind::StorageFull {
        Trouble::NoRoom
    } else {
        Trouble::CannotWrite
    }
}

fn unpack_into(
    new: &Path,
    drive: &Drive,
    task: &Task,
    stop: &AtomicBool,
    report: Report<'_>,
) -> Result<(), Trouble> {
    let folder = new.join(task.disc.to_string());
    fs::create_dir_all(&folder).map_err(|error| trouble(&error))?;
    let member = task.source.member.as_ref().ok_or(Trouble::Damaged)?;
    let mut receiver = Folder {
        folder,
        file: None,
        kept: 0,
        done: 0,
        reported: Instant::now(),
        stop,
        report,
    };
    let selection = member.selection(task.console);
    let path = drive.file(&task.source.path);
    // A library that gives up on a damaged archive must not take the menus with it.
    let result = catch_unwind(AssertUnwindSafe(|| {
        extract(&path, &selection, &mut receiver)
    }));
    let is_whole = receiver.kept >= member.size && receiver.kept > 0;
    match result {
        _ if stop.load(Ordering::Relaxed) => Err(Trouble::Cancelled),
        Ok(Ok(())) if is_whole => Ok(()),
        Ok(Err(ArchiveError::Output(error))) => Err(trouble(&error)),
        Ok(_) | Err(_) => Err(Trouble::Damaged),
    }
}

/// Adds the disc to the game, or replaces the game if that has another version.
fn put_in_place(new: &Path, drive: &Drive, task: &Task) -> io::Result<()> {
    let game = drive.unpacked_game(&task.game);
    let disc = task.disc.to_string();
    let version = fs::read_to_string(game.join(VERSION_FILE));
    if version.is_ok_and(|version| version == task.version) {
        sync_folder(&new.join(&disc))?;
        files::remove_folder(&game.join(&disc))?;
        fs::rename(new.join(&disc), game.join(&disc))?;
        return sync_folder(&game);
    }
    files::write(&new.join(VERSION_FILE), task.version.as_bytes())?;
    sync_folder(&new.join(&disc))?;
    sync_folder(new)?;
    files::remove_folder(&game)?;
    let console = drive.unpacked().join(task.console.id);
    fs::create_dir_all(&console)?;
    fs::rename(new, &game)?;
    sync_folder(&console)
}

fn sync_folder(folder: &Path) -> io::Result<()> {
    File::open(folder)?.sync_all()
}

/// Writes files into a folder, whatever folders their names mention.
struct Folder<'a> {
    folder: PathBuf,
    file: Option<File>,
    /// Bytes written, and bytes unpacked in all.
    kept: u64,
    done: u64,
    reported: Instant,
    stop: &'a AtomicBool,
    report: Report<'a>,
}

impl Folder<'_> {
    fn count(&mut self, bytes: usize) -> io::Result<()> {
        if self.stop.load(Ordering::Relaxed) {
            return Err(io::Error::other("it was stopped"));
        }
        let bytes = u64::try_from(bytes).unwrap_or(u64::MAX);
        self.done = self.done.saturating_add(bytes);
        if self.reported.elapsed() >= REPORT {
            self.reported = Instant::now();
            (self.report)(self.done);
        }
        Ok(())
    }
}

/// A name that the drive's filesystem takes, or `None` for hidden files.
fn safe_name(path: &str) -> Option<String> {
    let name = base_name(path);
    let is_allowed = |letter: char| !letter.is_control() && !r#":*?"<>|"#.contains(letter);
    let name = name.replace(|letter| !is_allowed(letter), "_");
    (!name.is_empty() && !name.starts_with('.')).then_some(name)
}

impl Write for Folder<'_> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.count(bytes.len())?;
        if let Some(file) = &mut self.file {
            file.write_all(bytes)?;
            let written = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
            self.kept = self.kept.saturating_add(written);
        }
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Receiver for Folder<'_> {
    fn start(&mut self, file: &ListedFile) -> io::Result<()> {
        let name = safe_name(&file.name);
        let file = name.map(|name| File::create(self.folder.join(name)));
        self.file = file.transpose()?;
        Ok(())
    }

    fn finish(&mut self) -> io::Result<()> {
        let file = self.file.take();
        file.map_or(Ok(()), |file| file.sync_all())
    }

    fn skip(&mut self, bytes: usize) -> io::Result<()> {
        self.count(bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_from_archives_stay_in_their_folder() {
        assert_eq!(safe_name("../../evil.sfc").unwrap(), "evil.sfc");
        assert_eq!(safe_name("a\\b: c?.cue").unwrap(), "b_ c_.cue");
        for name in ["", "a/", "..", "a/..", ".hidden", "a/.version"] {
            assert_eq!(safe_name(name), None, "{name}");
        }
    }
}
