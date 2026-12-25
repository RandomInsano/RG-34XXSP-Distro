//! `rg-cache`, the distribution's program that keeps unpacked games within their limit. See its first lines.

use std::ffi::OsStr;
use std::io;
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};

use crate::library::GameId;
use crate::menu::request::Trouble;
use crate::menu::room::Space;

#[derive(Clone, Debug)]
pub(super) struct StorageTool(pub(super) PathBuf);

impl StorageTool {
    fn run(&self, arguments: impl IntoIterator<Item = impl AsRef<OsStr>>) -> io::Result<Output> {
        let mut command = Command::new(&self.0);
        command.args(arguments).stdin(Stdio::null()).output()
    }

    /// The room for unpacked games. Nothing, if that cannot be found out.
    pub(super) fn space(&self) -> Space {
        let text = |argument: &str| {
            let output = self.run([argument]).ok();
            let output = output.filter(|output| output.status.success());
            output.map_or_else(String::new, |output| {
                String::from_utf8_lossy(&output.stdout).into_owned()
            })
        };
        let mut space = Space::from_text(&text("status"));
        space.share = text("share").trim().parse().unwrap_or(8);
        space
    }

    pub(super) fn set_share(&self, share: u64) {
        self.run_quietly(["share", &share.to_string()]);
    }

    /// Makes room for this many bytes, without removing the games in `keep`.
    pub(super) fn make_room(&self, bytes: u64, keep: &[GameId]) -> Result<(), Trouble> {
        let start = ["room".to_owned(), bytes.to_string()];
        let keep = keep.iter().map(ToString::to_string);
        match self.run(start.into_iter().chain(keep)) {
            Ok(output) if output.status.success() => Ok(()),
            Ok(output) if output.status.code() == Some(1) => Err(Trouble::NoRoom),
            _ => Err(Trouble::CannotWrite),
        }
    }

    pub(super) fn note_played(&self, game: &GameId) {
        // Fails for games that need no unpacking, which is right: they are not its business.
        let _ = self.run(["played", game.as_str()]);
    }

    pub(super) fn remove(&self, game: &GameId) {
        self.run_quietly(["drop", game.as_str()]);
    }

    /// Removes what a power cut left half done.
    pub(super) fn clean(&self) {
        self.run_quietly(["clean"]);
    }

    /// If it does not work, the next look at the storage shows how things are.
    fn run_quietly<const COUNT: usize>(&self, arguments: [&str; COUNT]) {
        match self.run(arguments) {
            Ok(output) if output.status.success() => {}
            Ok(output) => eprint!("rg-front: {}", String::from_utf8_lossy(&output.stderr)),
            Err(error) => eprintln!("rg-front: {}: {error}", self.0.display()),
        }
    }
}
