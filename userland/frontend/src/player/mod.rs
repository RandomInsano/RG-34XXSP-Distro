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
mod saved;
mod scripted;
pub mod session;
pub mod states;
mod watch;

use std::io;
use std::sync::mpsc::{Receiver, channel};

use crate::bluetooth::Status;
use crate::key::{Action, Key};
use crate::levels::Level;
use crate::seats::Player;
use crate::setup::Setup;
use game::Game;
use keeper::Kept;
use session::{Failure, Left, Session};

/// Something for the game's loop.
#[derive(Debug)]
enum Message {
    Button(Player, Key, Action),
    /// Where their left and right stick are, across and down.
    #[cfg(target_os = "linux")]
    Sticks(Player, [i16; 4]),
    /// What is connected over Bluetooth.
    Bluetooth(Status),
    /// A controller on the cable is not there any more.
    #[cfg(target_os = "linux")]
    Unplugged,
    /// The menus want to know whether the game still works.
    #[cfg(target_os = "linux")]
    AreYouThere,
    /// The volume or the brightness was changed.
    Level(Level),
    /// How strong the Wi-Fi network in use is, from 1 to 4.
    Signal(Option<u8>),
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
        let game = Game::start(setup, session, (sender, None))?;
        return Ok(scripted::run(setup, game, &messages)?);
    }
    #[cfg(target_os = "linux")]
    return handheld::run(setup, session, (sender, &messages));
    #[cfg(not(target_os = "linux"))]
    Err(io::Error::from(io::ErrorKind::Unsupported).into())
}
