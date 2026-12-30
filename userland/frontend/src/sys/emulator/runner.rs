//! Runs an emulator's steps in a thread of its own, so that a picture can be drawn while the next one is made.

use std::io;
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};
use std::thread;

/// As much as a program's first thread has: emulators expect it.
const STACK_SIZE: usize = 8 * 1024 * 1024;

#[derive(Debug)]
pub(super) struct Runner {
    begin: SyncSender<()>,
    done: Receiver<()>,
    is_running: bool,
}

impl Runner {
    /// The thread ends with this value.
    pub(super) fn new(step: extern "C" fn()) -> io::Result<Self> {
        let (begin, begun) = sync_channel(1);
        let (finished, done) = sync_channel(1);
        let thread = thread::Builder::new().name("emulator".to_owned());
        thread.stack_size(STACK_SIZE).spawn(move || {
            for () in begun {
                step();
                if finished.send(()).is_err() {
                    return;
                }
            }
        })?;
        Ok(Self {
            begin,
            done,
            is_running: false,
        })
    }

    /// Begins a step. The one before has to be finished.
    pub(super) fn begin(&mut self) {
        self.is_running = self.begin.send(()).is_ok();
    }

    /// Waits for the step that was begun. Whether there was one.
    pub(super) fn finish(&mut self) -> bool {
        std::mem::take(&mut self.is_running) && self.done.recv().is_ok()
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicU32, Ordering};

    use super::*;

    static STEPS: AtomicU32 = AtomicU32::new(0);

    extern "C" fn step() {
        STEPS.fetch_add(1, Ordering::Relaxed);
    }

    #[test]
    fn each_step_is_done_once_it_was_waited_for() {
        let mut runner = Runner::new(step).unwrap();
        assert!(!runner.finish());
        for number in 1..=100 {
            runner.begin();
            assert!(runner.finish());
            assert_eq!(STEPS.load(Ordering::Relaxed), number);
        }
        assert!(!runner.finish());
    }
}
