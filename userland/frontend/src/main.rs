//! The program for the handheld's built-in screen.

use std::process::ExitCode;

/// Fails, so that `rg-screen` shows the status page until there are menus to show.
fn main() -> ExitCode {
    eprintln!("rg-front: there are no menus yet");
    ExitCode::FAILURE
}
