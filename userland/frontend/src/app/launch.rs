//! Starts a game in a program of its own, so that a crash there comes back to the menus with the saves intact.

use std::path::Path;
use std::process::{Command, ExitStatus};

use super::{Display, Ending};
use crate::consoles::Program;
use crate::library::unpacked::launch_file;
use crate::menu::Menus;
use crate::menu::request::{Order, Trouble};
use crate::player::session::{Failure, Left, Session};
use crate::setup::Setup;

/// Plays a game until the user leaves it. What else it has to know comes from the menus.
pub(super) fn play(
    setup: &Setup,
    order: &Order,
    menus: &Menus,
    display: &mut dyn Display,
) -> Result<Left, Trouble> {
    let Order {
        game,
        console,
        source,
        disc,
        ..
    } = order;
    let file = launch_file(&setup.drive, (game, console), source, *disc);
    let file = file.ok_or(Trouble::NotAccepted)?;
    let ending = display.run(command(setup, order, menus, &file));
    match ending {
        Ok(Ending::ByItself(status)) => result(setup, order, status),
        #[cfg(any(target_os = "linux", test))]
        Ok(Ending::Closed) => Err(Trouble::Frozen),
        Err(error) => {
            eprintln!("rg-front: the game's program: {error}");
            Err(Trouble::NoEmulator)
        }
    }
}

fn command(setup: &Setup, order: &Order, menus: &Menus, file: &Path) -> Command {
    let session = Session {
        emulator: order.emulator.id.to_owned(),
        file: file.to_owned(),
        saves: setup.drive.saves(&order.game),
        version: order.version.clone(),
        title: order.title.clone(),
        state: order.state.clone(),
        begins_paused: order.begins_paused,
        disc: order.disc,
        discs: order.discs,
        shape: order.console.shape_in_thousandths(),
        patience: menus.patience(),
        zone: menus.zone(),
        players: menus.players(),
        movie: order.movie.as_ref().map(|path| setup.drive.file(path)),
    };
    // Not this program's own file: on the handheld that is the loader, which needs to be told more.
    let mut command = Command::new(setup.root.join("frontend"));
    let way = match order.emulator.program {
        Program::Libretro => "play",
        Program::LibretroOnChip => "play-on-chip",
    };
    command.arg(way).args(session.to_arguments());
    command
}

fn result(setup: &Setup, order: &Order, status: ExitStatus) -> Result<Left, Trouble> {
    if let Some(left) = status.code().and_then(Left::from_code) {
        return Ok(left);
    }
    eprintln!("rg-front: {} ended with {status}", order.emulator.name);
    let bios = order.console.bios;
    let needs_bios = bios.is_some_and(|name| !setup.drive.bios().join(name).exists());
    let is = |failure: Failure| status.code() == Some(failure.code().into());
    Err(if is(Failure::NoEmulator) {
        Trouble::NoEmulator
    } else if is(Failure::SaveUnreadable) {
        Trouble::SaveUnreadable
    } else if is(Failure::MovieRefused) {
        Trouble::MovieRefused
    } else if is(Failure::MovieForOther) {
        Trouble::MovieForOther
    } else if needs_bios {
        Trouble::NeedsBios
    } else if is(Failure::NotAccepted) {
        Trouble::NotAccepted
    } else {
        Trouble::Crashed
    })
}
