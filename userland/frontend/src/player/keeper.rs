//! Writes saves to the card on a thread of its own, so that a slow card never holds up a game.

use std::io;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread::{self, JoinHandle};

use super::Message;
use super::states::Place;
use crate::draw::picture::Picture;
use crate::files;
use crate::saves::{SaveReason, SaveState};

/// Something to write.
pub(super) enum Job {
    /// What the cartridge or memory card holds.
    Memory(PathBuf, Vec<u8>),
    /// A save state. The picture is made this large.
    State {
        state: Vec<u8>,
        picture: Option<(Picture, (usize, usize))>,
        about: (SaveReason, u64),
    },
}

/// What became of it.
#[derive(Debug)]
pub(super) enum Kept {
    Memory(io::Result<()>),
    State(io::Result<SaveState>),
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
            Job::State {
                state,
                picture,
                about,
            } => {
                let picture = picture.map(|(picture, (w, h))| picture.resized(w, h));
                Kept::State(place.keep(&state, picture.as_ref(), about))
            }
        };
        if let Kept::Memory(Err(error)) | Kept::State(Err(error)) = &kept {
            eprintln!("rg-front: saving: {error}");
        }
        // Nobody listens any more once the game is over.
        let _ = messages.send(Message::Kept(kept));
    }
}
