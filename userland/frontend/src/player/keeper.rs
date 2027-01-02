//! Writes saves to the card on a thread of its own, and reads their pictures, so that a slow card never holds up a game.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread::{self, JoinHandle};

use super::Message;
use super::states::{Occasion, Place};
use crate::draw::picture::Picture;
use crate::draw::screens::paused::PICTURE_SIZE;
use crate::files;
use crate::saves::{self, SaveReason, SaveState};

/// A save state to write.
pub(super) struct NewState {
    pub(super) state: Vec<u8>,
    /// Its picture, and how large to make it.
    pub(super) picture: Option<(Picture, (usize, usize))>,
    pub(super) about: (SaveReason, u64),
    /// The file of a save that stays, although this one would take its place.
    pub(super) spared: Option<PathBuf>,
}

/// Something to do on the card.
pub(super) enum Job {
    /// What the cartridge or memory card holds.
    Memory(PathBuf, Vec<u8>),
    State(NewState),
    /// Delete this save state.
    Delete(PathBuf),
    /// Read this picture of a save state.
    Picture(PathBuf),
}

/// What became of it.
#[derive(Debug)]
pub(super) enum Kept {
    Memory(io::Result<()>),
    /// The save states that are there now.
    State(io::Result<Vec<SaveState>>),
    Deleted(Vec<SaveState>),
    Picture(PathBuf, Option<Picture>),
}

pub(super) struct Keeper {
    jobs: Sender<Job>,
    thread: JoinHandle<()>,
}

impl Keeper {
    /// Says what became of each job in a message.
    pub(super) fn start(place: Place, messages: Sender<Message>) -> Self {
        let (jobs, receiver) = channel();
        let thread = thread::spawn(move || work(&place, &receiver, &messages));
        Self { jobs, thread }
    }

    pub(super) fn send(&self, job: Job) {
        // It only stops when this is gone.
        let _ = self.jobs.send(job);
    }

    /// Waits until everything has been written.
    pub(super) fn finish(self) {
        drop(self.jobs);
        let _ = self.thread.join();
    }
}

fn work(place: &Place, jobs: &Receiver<Job>, messages: &Sender<Message>) {
    for job in jobs {
        let kept = match job {
            Job::Memory(path, content) => Kept::Memory(files::write(&path, &content)),
            Job::State(state) => Kept::State(keep(place, state)),
            Job::Delete(path) => {
                if let Err(error) = saves::delete(&path) {
                    eprintln!("rg-front: cannot delete a save: {error}");
                }
                Kept::Deleted(place.states())
            }
            Job::Picture(path) => {
                // At the size it is shown.
                let picture = picture(&path).map(|it| it.fitted(PICTURE_SIZE.0, PICTURE_SIZE.1));
                Kept::Picture(path, picture)
            }
        };
        if let Kept::Memory(Err(error)) | Kept::State(Err(error)) = &kept {
            eprintln!("rg-front: saving: {error}");
        }
        // Nobody listens any more once the game is over.
        let _ = messages.send(Message::Kept(kept));
    }
}

/// Gives the save states that are there after that.
fn keep(place: &Place, new: NewState) -> io::Result<Vec<SaveState>> {
    let picture = new
        .picture
        .map(|(picture, (width, height))| picture.resized(width, height));
    let (reason, time) = new.about;
    let occasion = Occasion {
        reason,
        time,
        spared: new.spared.as_deref(),
    };
    place.keep(&new.state, picture.as_ref(), occasion)?;
    Ok(place.states())
}

/// The picture of a save state, if there is one that can be read.
pub(super) fn picture(path: &Path) -> Option<Picture> {
    Picture::decode(&files::load(path).ok()??).ok()
}
