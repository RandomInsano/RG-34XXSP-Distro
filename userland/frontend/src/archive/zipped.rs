//! Zip archives. Each file is packed on its own.

use std::io::{Read, Seek};

use zip::ZipArchive;

use super::{ArchiveError, ListedFile, Listing, Output, Selection};

pub(super) fn list(source: impl Read + Seek) -> Result<Listing, ArchiveError> {
    let archive =
        ZipArchive::new(source).map_err(|error| ArchiveError::Unreadable(error.to_string()))?;
    let files = (0..archive.len()).filter_map(|i| listed(&archive, i));
    Ok(Listing(files.collect()))
}

fn listed<R: Read + Seek>(archive: &ZipArchive<R>, place: usize) -> Option<ListedFile> {
    let file = archive.by_index_data(place).ok()?;
    let name = file.name().ok()?.into_owned();
    file.is_file().then_some(ListedFile {
        name,
        size: file.size(),
        block: place,
    })
}

pub(super) fn extract(
    source: impl Read + Seek,
    selection: &Selection,
    output: &mut Output<'_>,
) -> Result<(), String> {
    let mut archive = ZipArchive::new(source).map_err(|error| error.to_string())?;
    for i in 0..archive.len() {
        let Some(file) = listed(&archive, i).filter(|file| selection.includes(&file.name)) else {
            continue;
        };
        let mut content = archive.by_index(i).map_err(|error| error.to_string())?;
        output
            .copy(&file, &mut content)
            .map_err(|error| error.to_string())?;
    }
    Ok(())
}
