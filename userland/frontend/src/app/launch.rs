//! Starts a game in a program of its own, so that a crash there comes back to the menus with the saves intact.

use std::path::Path;
use std::process::{Command, ExitStatus};

use crate::consoles::Program;
use crate::library::unpacked::launch_file;
use crate::menu::request::{Order, Trouble};
use crate::player::session::{Failure, Session};
use crate::setup::Setup;

/// The separate program for Nintendo 64 games.
const NINTENDO_64: &str = "/opt/n64/n64";

/// Plays a game until the user leaves it.
pub(super) fn play(setup: &Setup, order: &Order) -> Result<(), Trouble> {
    let Order {
        game,
        console,
        source,
        disc,
        ..
    } = order;
    let file = launch_file(&setup.drive, (game, console), source, *disc);
    let file = file.ok_or(Trouble::NotAccepted)?;
    let mut command = command(setup, order, &file);
    let status = command.status().map_err(|error| {
        eprintln!("rg-front: {}: {error}", command.get_program().display());
        Trouble::NoEmulator
    })?;
    result(setup, order, status)
}

fn command(setup: &Setup, order: &Order, file: &Path) -> Command {
    match order.emulator.program {
        Program::Nintendo64(plugin) => {
            let mut command = Command::new(NINTENDO_64);
            command.arg(plugin).arg(file);
            command
        }
        Program::Libretro => {
            let session = Session {
                emulator: order.emulator.id.to_owned(),
                file: file.to_owned(),
                saves: setup.drive.saves(&order.game),
                version: order.version.clone(),
                title: order.title.clone(),
                state: order.state.clone(),
                disc: order.disc,
                shape: order.console.shape_in_thousandths(),
            };
            // Not this program's own file: on the handheld that is the loader, which needs to be told more.
            let mut command = Command::new(setup.root.join("frontend"));
            command.arg("play").args(session.to_arguments());
            command
        }
    }
}

fn result(setup: &Setup, order: &Order, status: ExitStatus) -> Result<(), Trouble> {
    if status.success() {
        return Ok(());
    }
    eprintln!("rg-front: {} ended with {status}", order.emulator.name);
    let bios = order.console.bios;
    let needs_bios = bios.is_some_and(|name| !setup.drive.bios().join(name).exists());
    let is = |failure: Failure| status.code() == Some(failure.code().into());
    Err(if is(Failure::NoEmulator) {
        Trouble::NoEmulator
    } else if is(Failure::SaveUnreadable) {
        Trouble::SaveUnreadable
    } else if needs_bios {
        Trouble::NeedsBios
    } else if is(Failure::NotAccepted) {
        Trouble::NotAccepted
    } else {
        Trouble::Crashed
    })
}
