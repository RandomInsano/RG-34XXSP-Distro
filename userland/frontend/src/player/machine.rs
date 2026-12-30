//! The console that a game runs in: starts the emulator, and tells it what the players hold.

use std::ffi::c_int;

use super::session::Session;
use crate::emulator_settings;
use crate::key::Key;
use crate::seats::Player;
use crate::setup::Setup;
use crate::sys::emulator::{Emulator, Error, Folders, hold_buttons};

/// The kernel's file for the screen, for emulators that draw with the graphics chip. `None` without a screen.
pub(super) type Card = Option<c_int>;

/// What a player holds.
#[derive(Debug, Default)]
pub(super) struct Held {
    pub(super) keys: Vec<Key>,
    /// Left and right stick, across and down.
    pub(super) sticks: [i16; 4],
}

pub(super) fn start(setup: &Setup, session: &Session, card: Card) -> Result<Emulator, Error> {
    let library = setup.emulators().join(format!("{}.so", session.emulator));
    let folders = Folders::new(&setup.system, &session.saves);
    let told = (folders, emulator_settings::of(&session.emulator));
    let emulator = Emulator::start(&library, &session.file, told)?;
    give_chip(emulator, card)
}

#[cfg(target_os = "linux")]
fn give_chip(mut emulator: Emulator, card: Card) -> Result<Emulator, Error> {
    emulator.give_chip(card)?;
    Ok(emulator)
}

#[cfg(not(target_os = "linux"))]
fn give_chip(emulator: Emulator, _: Card) -> Result<Emulator, Error> {
    Ok(emulator)
}

/// What a player holds from now on.
pub(super) fn hold(player: Player, held: &Held) {
    hold_buttons(player, &held.keys, held.sticks);
}
