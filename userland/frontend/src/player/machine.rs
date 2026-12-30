//! The console that a game runs in. A libretro emulator only moves when it is told to; a Nintendo 64 goes on by itself.

use std::path::Path;

#[cfg(target_os = "linux")]
use super::controller64;
use super::session::Session;
#[cfg(target_os = "linux")]
use crate::consoles::NINTENDO_64;
use crate::key::Key;
use crate::seats::Player;
use crate::setup::Setup;
use crate::sys::emulator::{Emulator, Error, Folders, Memory, hold_buttons};
#[cfg(target_os = "linux")]
use crate::sys::nintendo64::Nintendo64;

/// What a player holds.
#[derive(Debug, Default)]
pub(super) struct Held {
    pub(super) keys: Vec<Key>,
    /// Left and right stick, across and down.
    pub(super) sticks: [i16; 4],
}

#[derive(Debug)]
pub(super) enum Machine {
    Libretro(Emulator),
    #[cfg(target_os = "linux")]
    Nintendo64(Nintendo64),
}

impl Machine {
    pub(super) fn start(setup: &Setup, session: &Session) -> Result<Self, Error> {
        #[cfg(target_os = "linux")]
        if session.emulator == NINTENDO_64 {
            return Nintendo64::start(&session.file, &session.saves).map(Self::Nintendo64);
        }
        let library = setup.emulators().join(format!("{}.so", session.emulator));
        let folders = Folders::new(&setup.drive.bios(), &session.saves);
        Self::load(&library, &session.file, folders)
    }

    fn load(library: &Path, game: &Path, folders: Folders) -> Result<Self, Error> {
        Emulator::start(library, game, folders).map(Self::Libretro)
    }

    /// Whether it goes on, shows its pictures and plays its sound without being told to.
    pub(super) const fn runs_itself(&self) -> bool {
        match self {
            Self::Libretro(_) => false,
            #[cfg(target_os = "linux")]
            Self::Nintendo64(_) => true,
        }
    }

    /// Lets the game go on for one picture.
    pub(super) fn step(&mut self) {
        match self {
            Self::Libretro(emulator) => drop(emulator.step()),
            #[cfg(target_os = "linux")]
            Self::Nintendo64(_) => {}
        }
    }

    /// Lets the game go on for one picture while this one is painted.
    #[cfg(target_os = "linux")]
    pub(super) fn begin_step(&mut self) {
        if let Self::Libretro(emulator) = self {
            emulator.begin_step();
        }
    }

    /// Waits until that is done.
    #[cfg(target_os = "linux")]
    pub(super) fn finish_step(&mut self) {
        if let Self::Libretro(emulator) = self {
            emulator.finish_step();
        }
    }

    /// What a player holds from now on.
    pub(super) fn hold(&self, player: Player, held: &Held) {
        match self {
            Self::Libretro(_) => hold_buttons(player, &held.keys, held.sticks),
            #[cfg(target_os = "linux")]
            Self::Nintendo64(console) => {
                console.hold(player, controller64::held(&held.keys, held.sticks));
            }
        }
    }

    /// Lets the game stand still.
    pub(super) fn pause(&mut self) {
        match self {
            Self::Libretro(_) => {}
            #[cfg(target_os = "linux")]
            Self::Nintendo64(console) => console.pause(),
        }
    }

    /// Lets it go on.
    pub(super) fn resume(&mut self) {
        match self {
            Self::Libretro(_) => {}
            #[cfg(target_os = "linux")]
            Self::Nintendo64(console) => console.resume(),
        }
    }

    pub(super) fn state(&mut self) -> Option<Vec<u8>> {
        match self {
            Self::Libretro(emulator) => emulator.state(),
            #[cfg(target_os = "linux")]
            Self::Nintendo64(console) => console.state(),
        }
    }

    pub(super) fn restore(&mut self, state: &[u8]) -> Result<(), Error> {
        match self {
            Self::Libretro(emulator) => emulator.restore(state),
            #[cfg(target_os = "linux")]
            Self::Nintendo64(console) => console.restore(state),
        }
    }

    /// What a cartridge or memory card keeps, if that is left to us. Mupen64Plus writes it to the card itself.
    pub(super) fn memory(&mut self, kind: Memory) -> &mut [u8] {
        match self {
            Self::Libretro(emulator) => emulator.memory(kind),
            #[cfg(target_os = "linux")]
            Self::Nintendo64(_) => &mut [],
        }
    }

    pub(super) fn stop(self) {
        match self {
            Self::Libretro(emulator) => emulator.stop(),
            #[cfg(target_os = "linux")]
            Self::Nintendo64(console) => console.stop(),
        }
    }
}
