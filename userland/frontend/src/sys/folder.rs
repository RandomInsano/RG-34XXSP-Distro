//! Watching a folder for files that come and go.

use std::io;
use std::mem::MaybeUninit;
use std::os::fd::{AsFd, BorrowedFd, OwnedFd};
use std::path::Path;

use rustix::fs::inotify::{CreateFlags, Reader, WatchFlags, add_watch, init};
use rustix::io::Errno;

/// Room for what the kernel says at a time, in bytes. What does not fit comes the next time.
const ROOM: usize = 1024;

/// A folder that is being watched.
#[derive(Debug)]
pub(super) struct Folder(OwnedFd);

impl Folder {
    /// Starts watching.
    ///
    /// # Errors
    ///
    /// When there is no such folder.
    pub(super) fn watch(folder: &Path) -> io::Result<Self> {
        let watcher = init(CreateFlags::CLOEXEC | CreateFlags::NONBLOCK)?;
        // The rights of a new file may only be set once it is there.
        let what =
            WatchFlags::CREATE | WatchFlags::DELETE | WatchFlags::MOVED_TO | WatchFlags::ATTRIB;
        add_watch(&watcher, folder, what)?;
        Ok(Self(watcher))
    }

    /// Whether something changed since the last call. Does not wait.
    pub(super) fn has_changed(&self) -> bool {
        let mut room = [MaybeUninit::uninit(); ROOM];
        let mut reader = Reader::new(&self.0, &mut room);
        let mut has_changed = false;
        loop {
            match reader.next() {
                Ok(_) => has_changed = true,
                Err(Errno::INTR) => {}
                Err(_) => return has_changed,
            }
        }
    }
}

impl AsFd for Folder {
    fn as_fd(&self) -> BorrowedFd<'_> {
        self.0.as_fd()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_folder::test_folder;

    #[test]
    fn a_new_file_is_noticed_once() {
        let folder = test_folder("watched");
        let watched = Folder::watch(&folder).unwrap();
        assert!(!watched.has_changed());
        std::fs::write(folder.join("new"), "").unwrap();
        assert!(watched.has_changed());
        assert!(!watched.has_changed());
        assert!(Folder::watch(Path::new("/nonexistent")).is_err());
    }
}
