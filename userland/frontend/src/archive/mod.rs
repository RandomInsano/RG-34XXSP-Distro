//! Zip, 7z and RAR archives: what is in them, and getting it out.

use std::fmt;
use std::fs::File;
use std::io::{self, Read, Seek, Write};
use std::path::Path;

use crate::limits::ARCHIVE_MAX_FILES;

mod rar;
mod seven;
mod zipped;

/// A file in an archive.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListedFile {
    /// Its path inside the archive.
    pub name: String,
    /// Its unpacked size in bytes.
    pub size: u64,
    /// Files with the same number were packed as one: reaching the last means unpacking all before it.
    pub block: usize,
}

/// The files in an archive, in order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Listing(pub Vec<ListedFile>);

/// Which files of an archive are wanted.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Selection {
    /// All of them.
    Everything,
    /// The one with this path.
    One(String),
    /// Those whose own name starts like this, in any folder.
    NamedLike(String),
}

/// Why an archive could not be used.
#[derive(Debug)]
pub enum ArchiveError {
    /// It is damaged, or packed in a way we cannot read.
    Unreadable(String),
    /// The file could not be read from the card.
    Input(io::Error),
    /// What was unpacked could not be passed on.
    Output(io::Error),
}

/// Takes what comes out of an archive.
pub trait Receiver: Write {
    /// A wanted file starts here.
    ///
    /// # Errors
    ///
    /// When it cannot be taken. Unpacking stops.
    fn start(&mut self, file: &ListedFile) -> io::Result<()>;

    /// The file is complete and undamaged.
    ///
    /// # Errors
    ///
    /// When it could not be kept. Unpacking stops.
    fn finish(&mut self) -> io::Result<()>;

    /// Bytes that had to be unpacked although nobody wants them.
    ///
    /// # Errors
    ///
    /// To stop unpacking.
    fn skip(&mut self, bytes: usize) -> io::Result<()>;
}

/// The part of a path after the last slash. Archives made on Windows may have the other slash.
#[must_use]
pub fn base_name(path: &str) -> &str {
    path.rsplit(['/', '\\']).next().unwrap_or(path)
}

impl Selection {
    /// Whether the file with this path is wanted.
    #[must_use]
    pub fn includes(&self, path: &str) -> bool {
        match self {
            Self::Everything => true,
            Self::One(name) => name == path,
            Self::NamedLike(start) => base_name(path).starts_with(start.as_str()),
        }
    }
}

impl Listing {
    /// How many bytes the wanted files take.
    #[must_use]
    pub fn size(&self, selection: &Selection) -> u64 {
        let wanted = self.0.iter().filter(|file| selection.includes(&file.name));
        wanted.fold(0, |sum, file| file.size.saturating_add(sum))
    }

    /// How many bytes have to be unpacked to get at the wanted files.
    #[must_use]
    pub fn reach(&self, selection: &Selection) -> u64 {
        let (mut total, mut in_block) = (0_u64, 0_u64);
        let mut block = None;
        for file in &self.0 {
            if block != Some(file.block) {
                in_block = 0;
                block = Some(file.block);
            }
            in_block = in_block.saturating_add(file.size);
            if selection.includes(&file.name) {
                total = total.saturating_add(in_block);
                in_block = 0;
            }
        }
        total
    }
}

impl fmt::Display for ArchiveError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unreadable(why) => write!(formatter, "the archive cannot be read: {why}"),
            Self::Input(error) => write!(formatter, "the archive's file cannot be read: {error}"),
            Self::Output(error) => write!(formatter, "unpacking stopped: {error}"),
        }
    }
}

impl std::error::Error for ArchiveError {}

enum Format {
    Zip,
    Seven,
    Rar,
}

/// The kind of archive, from its first bytes: names can be wrong.
fn format_of(source: &mut (impl Read + Seek)) -> Result<Format, ArchiveError> {
    let mut start = [0; 4];
    source.read_exact(&mut start).map_err(|error| {
        if error.kind() == io::ErrorKind::UnexpectedEof {
            ArchiveError::Unreadable("it is almost empty".to_owned())
        } else {
            ArchiveError::Input(error)
        }
    })?;
    source.rewind().map_err(ArchiveError::Input)?;
    match &start {
        b"PK\x03\x04" | b"PK\x05\x06" | b"PK\x07\x08" => Ok(Format::Zip),
        b"7z\xbc\xaf" => Ok(Format::Seven),
        b"Rar!" => Ok(Format::Rar),
        _ => Err(ArchiveError::Unreadable("it is not an archive".to_owned())),
    }
}

/// Lists the files in the archive at `path`.
///
/// # Errors
///
/// When the archive is damaged, of an unknown kind or cannot be read.
pub fn list(path: &Path) -> Result<Listing, ArchiveError> {
    list_from(File::open(path).map_err(ArchiveError::Input)?)
}

/// Lists the files in an archive.
///
/// # Errors
///
/// When the archive is damaged, of an unknown kind or cannot be read.
pub fn list_from(mut source: impl Read + Seek) -> Result<Listing, ArchiveError> {
    let listing = match format_of(&mut source)? {
        Format::Zip => zipped::list(source),
        Format::Seven => seven::list(source),
        Format::Rar => rar::list(source),
    }?;
    if listing.0.len() > ARCHIVE_MAX_FILES {
        return Err(ArchiveError::Unreadable("it has too many files".to_owned()));
    }
    Ok(listing)
}

/// Unpacks the wanted files of the archive at `path`, in order.
///
/// # Errors
///
/// When the archive is damaged, or `receiver` gives an error.
pub fn extract(
    path: &Path,
    selection: &Selection,
    receiver: &mut dyn Receiver,
) -> Result<(), ArchiveError> {
    let source = File::open(path).map_err(ArchiveError::Input)?;
    extract_from(source, selection, receiver)
}

/// Unpacks the wanted files of an archive, in order.
///
/// # Errors
///
/// When the archive is damaged, or `receiver` gives an error.
pub fn extract_from(
    mut source: impl Read + Seek,
    selection: &Selection,
    receiver: &mut dyn Receiver,
) -> Result<(), ArchiveError> {
    let mut output = Output {
        receiver,
        error: None,
    };
    let result = match format_of(&mut source)? {
        Format::Zip => zipped::extract(source, selection, &mut output),
        Format::Seven => seven::extract(source, selection, &mut output),
        Format::Rar => rar::extract(source, selection, &mut output),
    };
    match output.error {
        Some(error) => Err(ArchiveError::Output(error)),
        None => result.map_err(ArchiveError::Unreadable),
    }
}

/// Remembers the receiver's error, so that it is not taken for damage: the libraries mix the two up.
struct Output<'a> {
    receiver: &'a mut dyn Receiver,
    error: Option<io::Error>,
}

impl Output<'_> {
    fn note<T>(&mut self, result: io::Result<T>) -> io::Result<T> {
        result.map_err(|error| {
            let kind = error.kind();
            self.error = Some(error);
            io::Error::from(kind)
        })
    }

    fn start(&mut self, file: &ListedFile) -> io::Result<()> {
        let result = self.receiver.start(file);
        self.note(result)
    }

    fn finish(&mut self) -> io::Result<()> {
        let result = self.receiver.finish();
        self.note(result)
    }

    /// Takes a whole file, which must have exactly the size the archive promised.
    fn copy(&mut self, file: &ListedFile, content: &mut dyn Read) -> io::Result<()> {
        self.start(file)?;
        let mut content = content.take(file.size.saturating_add(1));
        let mut buffer = vec![0; BUFFER_SIZE];
        let mut size = 0_u64;
        while let Some(bytes) = read_some(&mut content, &mut buffer)? {
            size = size.saturating_add(u64::try_from(bytes.len()).unwrap_or(u64::MAX));
            self.write_all(bytes)?;
        }
        if size != file.size {
            return Err(io::Error::other("a file has another size than promised"));
        }
        self.finish()
    }

    /// Unpacks a file nobody wants, because others behind it are.
    fn pass_over(&mut self, content: &mut dyn Read) -> io::Result<()> {
        let mut buffer = vec![0; BUFFER_SIZE];
        while let Some(bytes) = read_some(content, &mut buffer)? {
            let result = self.receiver.skip(bytes.len());
            self.note(result)?;
        }
        Ok(())
    }
}

const BUFFER_SIZE: usize = 256 * 1024;

/// The next bytes, or `None` at the end.
fn read_some<'a>(content: &mut dyn Read, buffer: &'a mut [u8]) -> io::Result<Option<&'a [u8]>> {
    let count = loop {
        match content.read(buffer) {
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            result => break result?,
        }
    };
    Ok(buffer.get(..count).filter(|bytes| !bytes.is_empty()))
}

impl Write for Output<'_> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let result = self.receiver.write(bytes);
        self.note(result)
    }

    fn flush(&mut self) -> io::Result<()> {
        let result = self.receiver.flush();
        self.note(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    /// Keeps everything, up to a number of bytes.
    #[derive(Default)]
    struct Kept {
        files: Vec<(String, Vec<u8>)>,
        finished: usize,
        room: Option<usize>,
    }

    impl Write for Kept {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            if self.room.is_some_and(|room| bytes.len() > room) {
                return Err(io::ErrorKind::StorageFull.into());
            }
            self.files.last_mut().unwrap().1.extend_from_slice(bytes);
            Ok(bytes.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    impl Receiver for Kept {
        fn start(&mut self, file: &ListedFile) -> io::Result<()> {
            self.files.push((file.name.clone(), Vec::new()));
            Ok(())
        }

        fn finish(&mut self) -> io::Result<()> {
            self.finished += 1;
            Ok(())
        }

        fn skip(&mut self, _bytes: usize) -> io::Result<()> {
            Ok(())
        }
    }

    const ZIP: &[u8] = include_bytes!("../../fuzz/seeds/archive/two-files.zip");
    const SEVEN: &[u8] = include_bytes!("../../fuzz/seeds/archive/two-files.7z");

    fn listed(name: &str, size: u64, block: usize) -> ListedFile {
        let name = name.to_owned();
        ListedFile { name, size, block }
    }

    #[test]
    fn both_kinds_list_their_files() {
        for archive in [ZIP, SEVEN] {
            let listing = list_from(Cursor::new(archive)).unwrap();
            let mut files: Vec<_> = listing
                .0
                .iter()
                .map(|file| (&*file.name, file.size))
                .collect();
            files.sort_unstable();
            assert_eq!(files, [("a.txt", 5), ("folder/b.txt", 2000)]);
        }
    }

    #[test]
    fn only_the_wanted_file_comes_out() {
        for archive in [ZIP, SEVEN] {
            let mut kept = Kept::default();
            let wanted = Selection::NamedLike("b.".to_owned());
            extract_from(Cursor::new(archive), &wanted, &mut kept).unwrap();
            assert_eq!(kept.finished, 1);
            assert_eq!(kept.files[0].1, b"b".repeat(2000));
        }
    }

    #[test]
    fn a_full_card_is_not_taken_for_damage() {
        for archive in [ZIP, SEVEN] {
            let mut kept = Kept {
                room: Some(1),
                ..Kept::default()
            };
            let error = extract_from(Cursor::new(archive), &Selection::Everything, &mut kept);
            assert!(matches!(error, Err(ArchiveError::Output(_))), "{error:?}");
        }
    }

    #[test]
    fn damage_is_noticed() {
        for archive in [ZIP, SEVEN] {
            for cut in [0, 3, 40, archive.len() / 2] {
                let mut kept = Kept::default();
                let source = Cursor::new(&archive[..cut]);
                let error = extract_from(source, &Selection::Everything, &mut kept);
                assert!(matches!(error, Err(ArchiveError::Unreadable(_))), "{cut}");
            }
        }
    }

    #[test]
    fn files_packed_as_one_have_to_be_unpacked_in_turn() {
        let listing = Listing(vec![
            listed("a", 1, 0),
            listed("b", 10, 0),
            listed("c", 100, 1),
            listed("d", 1000, 1),
        ]);
        let one = |name: &str| listing.reach(&Selection::One(name.to_owned()));
        assert_eq!((one("a"), one("b")), (1, 11));
        assert_eq!((one("c"), one("d")), (100, 1100));
        assert_eq!(listing.reach(&Selection::Everything), 1111);
        assert_eq!(listing.size(&Selection::One("d".to_owned())), 1000);
    }
}
