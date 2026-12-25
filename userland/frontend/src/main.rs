//! The program for the handheld's built-in screen.

use std::io::{self, BufWriter, Write};
use std::process::ExitCode;

use rg_front::app;
use rg_front::names;
use rg_front::setup::Setup;

/// Without arguments: the menus. `names`: how each name on standard input is read, for tests.
fn main() -> ExitCode {
    let command = std::env::args().nth(1);
    let result = match command.as_deref() {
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
