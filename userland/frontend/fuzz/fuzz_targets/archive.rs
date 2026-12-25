//! Feeds damaged archives to our handling of what the archive libraries return. The libraries see them too.
#![no_main]

use libfuzzer_sys::fuzz_target;
use std::io::{self, Cursor, Write};

use rg_front::archive::{ListedFile, Receiver, Selection, extract_from, list_from};

/// Checks that each file has the size it was announced with, and stops after a few megabytes.
#[derive(Default)]
struct Checked {
    expected: u64,
    seen: u64,
    total: usize,
}

impl Write for Checked {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.seen += bytes.len() as u64;
        self.skip(bytes.len())?;
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Receiver for Checked {
    fn start(&mut self, file: &ListedFile) -> io::Result<()> {
        self.expected = file.size;
        self.seen = 0;
        Ok(())
    }

    fn finish(&mut self) -> io::Result<()> {
        assert_eq!(self.seen, self.expected);
        Ok(())
    }

    fn skip(&mut self, bytes: usize) -> io::Result<()> {
        self.total += bytes;
        if self.total > 4 << 20 {
            Err(io::ErrorKind::StorageFull.into())
        } else {
            Ok(())
        }
    }
}

fuzz_target!(|archive: &[u8]| {
    let Ok(listing) = list_from(Cursor::new(archive)) else {
        return;
    };
    let last = listing
        .0
        .last()
        .map(|file| Selection::One(file.name.clone()));
    for selection in [Selection::Everything].into_iter().chain(last) {
        assert!(listing.reach(&selection) >= listing.size(&selection));
        let _ = extract_from(Cursor::new(archive), &selection, &mut Checked::default());
    }
});
