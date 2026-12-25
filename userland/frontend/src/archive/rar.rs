//! RAR archives, in one part. A solid one has all files packed together.

use std::io::{self, Read, Seek, Write};

use rar_reader::{Archive, Error, Limits};

use super::{ArchiveError, ListedFile, Listing, Output, Selection};
use crate::limits::{ARCHIVE_MAX_FILES, ARCHIVE_MAX_MEMORY};

fn open<R: Read + Seek>(source: R) -> Result<Archive<R>, Error> {
    let mut limits = Limits::default();
    limits.max_memory = u64::try_from(ARCHIVE_MAX_MEMORY).unwrap_or(limits.max_memory);
    limits.max_entries = u32::try_from(ARCHIVE_MAX_FILES).unwrap_or(limits.max_entries);
    Archive::with_limits(source, limits)
}

pub(super) fn list(source: impl Read + Seek) -> Result<Listing, ArchiveError> {
    let archive = open(source).map_err(|error| ArchiveError::Unreadable(error.to_string()))?;
    Ok(Listing(files(&archive).map(|(_, file)| file).collect()))
}

/// The files, each with its place in the archive.
fn files<R: Read + Seek>(archive: &Archive<R>) -> impl Iterator<Item = (usize, ListedFile)> {
    let entries = archive.entries().iter().enumerate();
    entries.filter_map(|(place, entry)| {
        let block = if archive.is_solid() { 0 } else { place };
        let name = entry.name.clone();
        let size = entry.size;
        let file = ListedFile { name, size, block };
        entry.is_file().then_some((place, file))
    })
}

pub(super) fn extract(
    source: impl Read + Seek,
    selection: &Selection,
    output: &mut Output<'_>,
) -> Result<(), String> {
    let mut archive = open(source).map_err(|error| error.to_string())?;
    let is_solid = archive.is_solid();
    let mut files: Vec<_> = files(&archive).collect();
    let last = files
        .iter()
        .rposition(|(_, file)| selection.includes(&file.name));
    files.truncate(last.map_or(0, |last| last.saturating_add(1)));
    for (place, file) in files {
        if selection.includes(&file.name) {
            output.start(&file).map_err(|error| error.to_string())?;
            // Checks the size and the checksum as well.
            archive
                .extract(place, output)
                .map_err(|error| error.to_string())?;
            output.finish().map_err(|error| error.to_string())?;
        } else if is_solid {
            archive
                .extract(place, &mut Skipped(output))
                .map_err(|error| error.to_string())?;
        }
    }
    Ok(())
}

/// Counts what is unpacked for the sake of the files behind it.
struct Skipped<'a, 'b>(&'a mut Output<'b>);

impl Write for Skipped<'_, '_> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let result = self.0.receiver.skip(bytes.len());
        self.0.note(result)?;
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}
