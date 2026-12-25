//! Plays one game in an emulator, in a program of its own.

mod face;
mod game;
#[cfg(target_os = "linux")]
mod handheld;
mod keeper;
#[cfg(any(target_os = "linux", test))]
pub(crate) mod link;
mod machine;
mod memory;
mod notices;
mod pause;
mod scripted;
pub mod session;
pub mod states;

use std::io;
use std::sync::mpsc::{Receiver, channel};

use crate::key::{Action, Key};
use crate::setup::Setup;
use game::Game;
use keeper::Kept;
use session::{Failure, Left, Session};

/// Something for the game's loop.
#[derive(Debug)]
enum Message {
    Button(Key, Action),
    /// Where the left and right stick are, across and down.
    #[cfg(target_os = "linux")]
    Sticks([i16; 4]),
    /// The menus want to know whether the game still works.
    #[cfg(target_os = "linux")]
    AreYouThere,
    /// The battery's level in percent.
    Battery(u8),
    Kept(Kept),
    /// The handheld is switching off.
    SwitchOff,
}

/// Why a game ended in an error.
#[derive(Debug)]
pub enum Error {
    /// It never started.
    NotStarted(Failure),
    /// The screen or the script stopped working.
    Device(io::Error),
}

impl From<Failure> for Error {
    fn from(failure: Failure) -> Self {
        Self::NotStarted(failure)
    }
}

impl From<io::Error> for Error {
    fn from(error: io::Error) -> Self {
        Self::Device(error)
    }
}

/// Plays a game until the user leaves it.
///
/// # Errors
///
/// When it does not start, or the device stops working.
pub fn play(setup: &Setup, session: Session) -> Result<Left, Error> {
    // While this is open, the drive cannot be taken away.
    let _held = setup.drive.hold()?;
    let (sender, messages): (_, Receiver<Message>) = channel();
    if setup.shots.is_some() {
        let game = Game::start(setup, session, sender)?;
        return Ok(scripted::run(setup, game, &messages)?);
    }
    #[cfg(target_os = "linux")]
    return handheld::run(setup, session, (sender, &messages));
    #[cfg(not(target_os = "linux"))]
    Err(io::Error::from(io::ErrorKind::Unsupported).into())
}
