//! 7z archives. Files are packed together in blocks, usually all in one.

use std::io::{Read, Seek};

use sevenz_rust2::{Archive, ArchiveEntry, BlockDecoder, Error, Password};

use super::{ArchiveError, ListedFile, Listing, Output, Selection};
use crate::limits::ARCHIVE_MAX_MEMORY;

/// The library counts memory in KiB.
const MEMORY_KIB: usize = ARCHIVE_MAX_MEMORY / 1024;
/// One: a game may be running.
const THREADS: u32 = 1;

fn open(source: &mut (impl Read + Seek)) -> Result<Archive, Error> {
    Archive::read_with_memory_limit(source, &Password::empty(), MEMORY_KIB)
}

fn listed(entry: &ArchiveEntry, block: usize) -> Option<ListedFile> {
    (!entry.is_directory && !entry.is_anti_item).then(|| ListedFile {
        name: entry.name.clone(),
        size: entry.size,
        block,
    })
}

pub(super) fn list(mut source: impl Read + Seek) -> Result<Listing, ArchiveError> {
    let archive = open(&mut source).map_err(|error| ArchiveError::Unreadable(error.to_string()))?;
    let blocks = archive.stream_map.file_block_index.iter();
    let files = archive
        .files
        .iter()
        .zip(blocks)
        .filter_map(|(entry, block)| {
            // Empty files are in no block.
            listed(entry, block.unwrap_or(archive.blocks.len()))
        });
    Ok(Listing(files.collect()))
}

pub(super) fn extract(
    mut source: impl Read + Seek,
    selection: &Selection,
    output: &mut Output<'_>,
) -> Result<(), String> {
    let archive = open(&mut source).map_err(|error| error.to_string())?;
    for block in 0..archive.blocks.len() {
        extract_block(&mut source, (&archive, block), selection, output)
            .map_err(|error| error.to_string())?;
    }
    Ok(())
}

/// Stops after the last wanted file of a block, and leaves blocks without any alone.
fn extract_block(
    source: &mut (impl Read + Seek),
    (archive, block): (&Archive, usize),
    selection: &Selection,
    output: &mut Output<'_>,
) -> Result<(), Error> {
    let password = Password::empty();
    let decoder =
        BlockDecoder::new_with_memory_limit(THREADS, MEMORY_KIB, block, archive, &password, source);
    let wanted =
        |entry: &ArchiveEntry| listed(entry, block).filter(|file| selection.includes(&file.name));
    let mut left = decoder.entries().iter().filter_map(wanted).count();
    if left == 0 {
        return Ok(());
    }
    decoder.for_each_entries(&mut |entry: &ArchiveEntry, content: &mut dyn Read| {
        if let Some(file) = wanted(entry) {
            output.copy(&file, content)?;
            left = left.saturating_sub(1);
        } else {
            output.pass_over(content)?;
        }
        Ok(left > 0)
    })?;
    Ok(())
}
