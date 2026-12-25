//! The program for the handheld's built-in screen.

use std::ffi::OsString;
use std::io::{self, BufWriter, Write};
use std::process::ExitCode;

use rg_front::app;
use rg_front::covers::tile;
use rg_front::names;
use rg_front::player::session::Session;
use rg_front::player::{self, Error};
use rg_front::setup::Setup;

/// Without arguments: the menus. `play`: one game, with the arguments of a [`Session`]. `fit-cover`: a
/// downloaded picture on standard input as a tile on standard output. `names`: how each name on standard input is
/// read, for tests.
fn main() -> ExitCode {
    let mut arguments = std::env::args_os().skip(1);
    let command = arguments.next().and_then(|name| name.into_string().ok());
    let result = match command.as_deref() {
        Some("play") => return play(arguments.collect()),
        Some("fit-cover") => tile::fit(),
        Some("names") => explain_names(),
        _ => app::run(Setup::from_environment()),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("rg-front: {error}");
            ExitCode::FAILURE
        }
    }
}

fn play(arguments: Vec<OsString>) -> ExitCode {
    let Some(session) = Session::from_arguments(arguments) else {
        eprintln!("rg-front: play is only for the menus");
        return ExitCode::from(64);
    };
    match player::play(&Setup::from_environment(), session) {
        Ok(left) => ExitCode::from(left.code()),
        Err(Error::NotStarted(failure)) => ExitCode::from(failure.code()),
        Err(Error::Device(error)) => {
            eprintln!("rg-front: {error}");
            ExitCode::FAILURE
        }
    }
}

/// A line for each: title, label, kind, disc, languages as bits, whether it is early, then every tag's meaning.
fn explain_names() -> io::Result<()> {
    let mut output = BufWriter::new(io::stdout().lock());
    for line in io::stdin().lines() {
        let name = names::read(&line?);
        let traits = &name.traits;
        let kind = names::Kind::ALL
            .iter()
            .position(|kind| *kind == traits.kind);
        write!(
            output,
            "{}|{}|{}|{}|{:x}|{}",
            name.title.shown,
            traits.label,
            kind.unwrap_or_default(),
            name.disc.unwrap_or_default(),
            traits.speaks.bits(),
            u8::from(traits.is_early),
        )?;
        for note in names::read_notes(&name.without_disc) {
            write!(output, "|{}={}", note.tag, note.text)?;
        }
        writeln!(output)?;
    }
    output.flush()
}
