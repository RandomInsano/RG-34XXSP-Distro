//! The film at the start, when a small program of its own plays it (`start`): that one needs nothing from the card, so the
//! film is there almost as soon as the LCD is on. It and the menus, or a game, never talk directly. They leave each other files in a
//! folder, and the film's program holds a lock for as long as it has the screen, also if it crashes.

use std::fs::{self, File};
use std::io;
#[cfg(target_os = "linux")]
use std::os::fd::AsFd;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::thread;
use std::time::{Duration, Instant};

#[cfg(target_os = "linux")]
use super::splash;
use super::splash::Cue;
#[cfg(target_os = "linux")]
use crate::draw::canvas::Canvas;
#[cfg(target_os = "linux")]
use crate::sys::screen::Screen;

/// Where the files are.
#[cfg(target_os = "linux")]
pub(crate) const FOLDER: &str = "/run/rg-early-film";
/// How often either looks for news. Shorter than a picture.
const GLANCE: Duration = Duration::from_millis(10);
/// The last picture stays until the menus put theirs over it, but not for ever if there are none.
const LONGEST_HOLD: Duration = Duration::from_secs(10);

/// The files, by what they say.
#[derive(Clone, Debug)]
pub(crate) struct Notes(PathBuf);

impl Notes {
    /// For the start of the handheld: makes the folder, and gives the lock to pass on to the film's program.
    pub(crate) fn begin(folder: &Path) -> io::Result<(Self, File)> {
        fs::create_dir_all(folder)?;
        let notes = Self(folder.to_owned());
        let lock = File::create(notes.lock())?;
        lock.lock()?;
        Ok((notes, lock))
    }

    /// For the menus: the film's, unless there is none or the menus had the screen since.
    pub(super) fn find(folder: &Path) -> Option<Self> {
        let notes = Self(folder.to_owned());
        (notes.lock().exists() && !notes.taken().exists()).then_some(notes)
    }

    fn lock(&self) -> PathBuf {
        self.0.join("lock")
    }

    fn taken(&self) -> PathBuf {
        self.0.join("taken")
    }

    fn cue(&self, cue: Cue) -> PathBuf {
        self.0.join(match cue {
            Cue::Ready => "ready",
            Cue::Stop => "stop",
        })
    }

    /// Tells the film's program.
    pub(crate) fn tell(&self, cue: Cue) -> io::Result<()> {
        File::create(self.cue(cue)).map(drop)
    }

    /// The film that has the screen now, or left its last picture there.
    #[cfg(target_os = "linux")]
    pub(crate) fn current() -> Option<Self> {
        Self::find(Path::new(FOLDER))
    }

    /// Ends the film, and comes back once the screen can be taken. The film's last picture stays until [`Self::take`].
    pub(crate) fn end(&self) -> io::Result<()> {
        self.tell(Cue::Stop)?;
        self.wait_for_end(&channel().1)
    }

    /// Tells the film's program that someone else has the screen.
    pub(crate) fn take(&self) -> io::Result<()> {
        File::create(self.taken()).map(drop)
    }

    /// For the menus: passes on what they say until the film is over.
    pub(super) fn wait_for_end(&self, cues: &Receiver<Cue>) -> io::Result<()> {
        let lock = File::open(self.lock())?;
        while lock.try_lock().is_err() {
            match cues.recv_timeout(GLANCE) {
                Ok(cue) => self.tell(cue)?,
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => thread::sleep(GLANCE),
            }
        }
        Ok(())
    }

    /// For the film's program: what the menus say.
    fn listen(&self) -> Receiver<Cue> {
        let (sender, cues) = channel();
        let notes = self.clone();
        thread::spawn(move || notes.pass_on(&sender));
        cues
    }

    fn pass_on(&self, sender: &Sender<Cue>) {
        for cue in [Cue::Ready, Cue::Stop] {
            // Stopping may come first, and then nobody waits for the other any more.
            while !self.cue(cue).exists() && !self.cue(Cue::Stop).exists() {
                thread::sleep(GLANCE);
            }
            if sender.send(cue).is_err() {
                return;
            }
        }
    }

    /// For the film's program: keeps the last picture until the menus have the screen.
    fn hold(&self) {
        let start = Instant::now();
        while !self.taken().exists() && start.elapsed() < LONGEST_HOLD {
            thread::sleep(GLANCE);
        }
    }
}

/// Shows the film on a screen that is lent to it, and lets the next one have that. `lock` is from [`Notes::begin`].
#[cfg(target_os = "linux")]
pub(super) fn perform(
    film: &[u8],
    (notes, lock): (&Notes, File),
    mut screen: Screen,
) -> io::Result<()> {
    splash::play(film, &notes.listen(), &mut |picture| screen.show(picture))?;
    screen.wait()?;
    screen.offer()?;
    lock.unlock()?;
    notes.hold();
    Ok(())
}

/// The film's program. Standard input is the lock from [`Notes::begin`].
#[cfg(target_os = "linux")]
pub(crate) fn play(film: &Path) -> io::Result<()> {
    let lock = File::from(io::stdin().as_fd().try_clone_to_owned()?);
    let notes = Notes(FOLDER.into());
    let file = fs::read(film)?;
    let screen = super::handheld::take_screen(&Canvas::default())?;
    perform(&file, (&notes, lock), screen)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_folder::test_folder;

    #[test]
    fn the_menus_wait_until_the_film_lets_go() {
        let folder = test_folder("early-wait");
        let (notes, lock) = Notes::begin(&folder.join("notes")).unwrap();
        let (sender, cues) = channel();
        sender.send(Cue::Stop).unwrap();
        let film = thread::spawn(move || {
            let heard = notes.listen();
            assert_eq!(heard.recv(), Ok(Cue::Ready));
            assert_eq!(heard.recv(), Ok(Cue::Stop));
            lock.unlock().unwrap();
        });
        let menus = Notes::find(&folder.join("notes")).unwrap();
        menus.wait_for_end(&cues).unwrap();
        film.join().unwrap();
    }

    #[test]
    fn a_game_ends_the_film_itself() {
        let folder = test_folder("early-game");
        let (notes, lock) = Notes::begin(&folder.join("notes")).unwrap();
        let film = thread::spawn(move || {
            let heard = notes.listen();
            while heard.recv() != Ok(Cue::Stop) {}
            lock.unlock().unwrap();
        });
        Notes::find(&folder.join("notes")).unwrap().end().unwrap();
        film.join().unwrap();
    }

    #[test]
    fn a_film_that_crashed_lets_go_too() {
        let folder = test_folder("early-crash");
        let (notes, lock) = Notes::begin(&folder.join("notes")).unwrap();
        drop(lock);
        notes.wait_for_end(&channel().1).unwrap();
    }

    #[test]
    fn it_is_over_once_the_menus_have_the_screen() {
        let folder = test_folder("early-over");
        let notes = folder.join("notes");
        assert!(Notes::find(&notes).is_none());
        let _begun = Notes::begin(&notes).unwrap();
        let found = Notes::find(&notes).unwrap();
        found.take().unwrap();
        assert!(Notes::find(&notes).is_none());
        found.hold();
    }
}
