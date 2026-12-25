//! Checks the game whose page is open, on a thread of its own. Another page or a game that starts stops it.

use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;

use super::Message;
use crate::copies::{Finding, look_up};
use crate::library::unpacked::launch_file;
use crate::menu::request::{Check, Event};
use crate::setup::Setup;

/// Gives where to send the game to check now, or None for no game.
pub(super) fn start(setup: &Setup, messages: Sender<Message>) -> Sender<Option<Check>> {
    let (sender, wanted) = channel();
    let setup = setup.clone();
    thread::spawn(move || {
        let mut next = wanted.recv().ok();
        while let Some(check) = next {
            next = match check {
                None => wanted.recv().ok(),
                Some(check) => run(&setup, check, (&wanted, &messages)),
            };
        }
    });
    sender
}

/// Gives what to do next. None: nothing any more.
fn run(
    setup: &Setup,
    check: Check,
    (wanted, messages): (&Receiver<Option<Check>>, &Sender<Message>),
) -> Option<Option<Check>> {
    let mut next = None;
    let mut told = 0;
    let result = look_at(setup, &check, |percent| {
        if percent > told {
            told = percent;
            let read = Event::Checking(check.clone(), percent);
            // Without the menus, the next thing sent ends this thread.
            let _ = messages.send(Message::Event(read));
        }
        next = wanted.try_iter().last();
        next.is_none()
    });
    if next.is_some() {
        return next;
    }
    messages
        .send(Message::Event(Event::Checked(check, result)))
        .ok()?;
    wanted.recv().ok()
}

fn look_at(setup: &Setup, check: &Check, goes_on: impl FnMut(u8) -> bool) -> Option<Finding> {
    // A computer may take the drive right after this, but not in the middle.
    let _held = setup.drive.hold().ok()?;
    let console = check.console;
    let file = launch_file(&setup.drive, (&check.game, console), &check.source, 1)?;
    let result = look_up(&setup.lists, console.id, &file, goes_on);
    result
        .map_err(|error| eprintln!("rg-front: {}: {error}", file.display()))
        .ok()?
}
