//! What the menus ask the rest of the program to do, and what it tells them.

use std::path::PathBuf;
use std::sync::Arc;

use super::room::{Plays, Space};
use crate::about::Facts;
use crate::bluetooth;
use crate::consoles::{Console, Emulator};
use crate::copies::Finding;
use crate::drive::Format;
use crate::library::unpacked::UnpackedGames;
use crate::library::{GameId, Library, Source};
use crate::power::Off;
use crate::saves::Saves;
use crate::seats::Seats;
use crate::settings::Settings;
use crate::wifi::{News, Wish};

/// Something that takes time or touches the drive. They are done in the order they were made.
#[derive(Clone, Debug, PartialEq)]
pub enum Request {
    /// Unpack a disc.
    Unpack(Box<Task>),
    /// Stop unpacking.
    Stop(JobId),
    /// Remove an unpacked game, or one disc of it.
    Remove {
        /// The game.
        game: GameId,
        /// One disc, or all of them.
        disc: Option<u8>,
    },
    /// Give unpacked games this share of the card: 8 is an eighth.
    SetShare(u64),
    /// Look at what is unpacked. The number comes back with the answer.
    LookAtStorage(u32),
    /// Write the settings.
    SaveSettings(String),
    /// Delete a save state, with its picture.
    DeleteSave(PathBuf),
    /// Play a game. The menus wait until it ends.
    Play(Box<Order>),
    /// Set the handheld's clock to this many seconds since 1970, in Greenwich.
    SetClock(u64),
    /// Keep that time while the handheld is off.
    KeepClock,
    /// Set how bright the screen is, from 1 to 10.
    SetLight(u8),
    /// Find out about the handheld.
    LookAtHandheld,
    /// Do something with Wi-Fi. The number comes back with how things are after that.
    Wifi(u32, Wish),
    /// Do something with Bluetooth. [`bluetooth::News::Ended`] comes back.
    Bluetooth(bluetooth::Wish),
    /// Give the controllers these players from now on.
    SetSeats(Seats),
    /// Set up the new games drive.
    SetUpDrive(Format),
    /// Put the handheld away. Always the last, as what was asked for before it has to be done by then.
    Off(Off),
}

/// Tells one time of unpacking from the next.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct JobId(pub u32);

/// A disc to unpack.
#[derive(Clone, Debug, PartialEq)]
pub struct Task {
    /// Comes back with everything said about it.
    pub job: JobId,
    /// The game.
    pub game: GameId,
    /// What it was made for.
    pub console: &'static Console,
    /// The full name of the version.
    pub version: String,
    /// The number of the disc, from 1.
    pub disc: u8,
    /// Where it comes from.
    pub source: Source,
    /// Bytes to make room for: its own, and what is still to come from others.
    pub bytes: u64,
    /// Every unpacked game that has to stay.
    pub keep: Vec<GameId>,
}

/// A game to play.
#[derive(Clone, Debug, PartialEq)]
pub struct Order {
    /// The game.
    pub game: GameId,
    /// Its name to show.
    pub title: String,
    /// What it was made for.
    pub console: &'static Console,
    /// The full name of the version.
    pub version: String,
    /// The number of the disc, from 1.
    pub disc: u8,
    /// How many discs it has.
    pub discs: u8,
    /// Where it comes from.
    pub source: Source,
    /// What plays it.
    pub emulator: &'static Emulator,
    /// The save state to go on from.
    pub state: Option<PathBuf>,
    /// The path on the drive of the speedrun to watch, if the user does not play.
    pub movie: Option<String>,
    /// It waits in the pause menu until the user goes on.
    pub begins_paused: bool,
}

/// Something that happened outside the menus.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// The games on the drive, with everything about them.
    Library(Box<Contents>),
    /// The user's choices and history. None if there are any that cannot be read: nothing is saved over them.
    Settings(Option<Settings>),
    /// The drive was looked at in full, so the library is complete.
    LibraryIsComplete,
    /// What is unpacked.
    Storage(Box<Storage>),
    /// The save states there are now.
    Saves(Saves),
    /// So many bytes were unpacked, wanted or not.
    Progressed(JobId, u64),
    /// Unpacking ended.
    JobEnded(JobId, Result<Unpacking, Trouble>),
    /// The game that was asked for ended.
    GameEnded(GameId, Result<(), Trouble>),
    /// A game was looked up in the lists of known copies. None if that could not be done.
    Checked(Check, Option<Finding>),
    /// This many percent of a game have been read to find that out.
    Checking(Check, u8),
    /// Where the games drive is now.
    Drive(DriveState),
    /// How its files are stored. Comes before the news that it is here.
    Format(Format),
    /// The new games drive is being set up.
    SettingUp(SettingUp),
    /// The battery's level in percent.
    Battery(Option<u8>),
    /// How strong the Wi-Fi network in use is, from 1 to 4. None without one.
    Signal(Option<u8>),
    /// How bright the screen is, from 1 to 10. None if that cannot be set.
    Light(Option<u8>),
    /// The answer to [`Request::LookAtHandheld`].
    Facts(Facts),
    /// Something about Wi-Fi.
    Wifi(News),
    /// Something about Bluetooth.
    Bluetooth(bluetooth::News),
    /// A controller came or went, or changed its player.
    Seats(Seats),
}

/// A game to look up in the lists of known copies.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Check {
    /// The game.
    pub game: GameId,
    /// Its console.
    pub console: &'static Console,
    /// The name of the version that is there.
    pub version: String,
    /// Where it comes from.
    pub source: Source,
}

/// The games on the drive, with everything about them.
#[derive(Clone, Debug, Default)]
pub struct Contents {
    /// The games.
    pub library: Arc<Library>,
    /// What is unpacked.
    pub storage: Storage,
    /// The save states.
    pub saves: Saves,
}

impl PartialEq for Contents {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.library, &other.library) && self.storage == other.storage
    }
}

/// What is unpacked, and the room for it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Storage {
    /// The number from [`Request::LookAtStorage`].
    pub number: u32,
    /// The games.
    pub unpacked: UnpackedGames,
    /// The room.
    pub space: Space,
    /// How often they were played.
    pub plays: Plays,
}

/// How long unpacking took, in milliseconds. 0 if that says nothing about the next time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Unpacking(pub u64);

/// Why a game is not unpacked, or did not play.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trouble {
    /// The archive cannot be read.
    Damaged,
    /// There is no room for it.
    NoRoom,
    /// The drive did not take it.
    CannotWrite,
    /// It was stopped, so there is nothing to tell.
    Cancelled,
    /// The emulator did not take it, and a file from the console is missing.
    NeedsBios,
    /// The emulator did not take it.
    NotAccepted,
    /// The game's save cannot be loaded.
    SaveUnreadable,
    /// The speedrun is damaged, or of a kind that we do not know.
    MovieRefused,
    /// The speedrun is for another version of the game.
    MovieForOther,
    /// The emulator is not there or does not start.
    NoEmulator,
    /// It ended by itself.
    Crashed,
    /// It did not answer any more, and was closed.
    Frozen,
}

/// How far setting up a new games drive is. When it is done, the drive is here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingUp {
    /// So many percent are done.
    Done(u8),
    /// It did not work.
    Failed,
}

/// Where the games drive is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DriveState {
    /// Here.
    #[default]
    Here,
    /// At a computer, on the cable.
    AtComputer,
    /// Not to be found.
    Missing,
    /// There for the first time. The user has yet to say how to store files on it.
    New,
}
