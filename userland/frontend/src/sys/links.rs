//! What is connected over Bluetooth, from the file that `rg-bt` keeps while it runs: no other program is needed to read
//! it, and the kernel says when it changes.

use std::fs;
use std::path::Path;

use crate::bluetooth::{Status, read_status};
#[cfg(target_os = "linux")]
use crate::levels::Turn;
#[cfg(target_os = "linux")]
use {
    super::folder::Folder,
    rustix::event::{PollFd, PollFlags, poll},
    rustix::io::retry_on_intr,
    std::io,
    std::process::{Command, Stdio},
    std::thread,
};

/// How things are now. Nothing is connected while Bluetooth does not run.
#[must_use]
pub fn look(state: &Path) -> Status {
    let text = fs::read(state);
    text.map(|text| read_status(&String::from_utf8_lossy(&text)))
        .unwrap_or_default()
}

/// Calls `tell` at the start and whenever something may have changed, on a thread of its own, until it says no.
#[cfg(target_os = "linux")]
pub fn watch(state: &Path, mut tell: impl FnMut() -> bool + Send + 'static) {
    let folder = state
        .parent()
        .map_or(Err(io::ErrorKind::NotFound.into()), |folder| {
            // Bluetooth may start later.
            fs::create_dir_all(folder)?;
            Folder::watch(folder)
        });
    thread::spawn(move || {
        let mut goes_on = tell();
        let folder = match folder {
            Ok(folder) => folder,
            Err(error) => return eprintln!("rg-front: Bluetooth: {error}"),
        };
        while goes_on {
            let mut waits = [PollFd::new(&folder, PollFlags::IN)];
            if retry_on_intr(|| poll(&mut waits, None)).is_err() {
                return;
            }
            if folder.has_changed() {
                goes_on = tell();
            }
        }
    });
}

/// Makes the headphones louder or quieter. Gives their volume after that, or nothing if none have the sound.
#[cfg(target_os = "linux")]
pub fn turn_volume(tool: &Path, state: &Path, turn: Turn) -> Option<u8> {
    look(state).volume?;
    let what = match turn {
        Turn::Up => "louder",
        Turn::Down => "quieter",
    };
    let mut command = Command::new(tool);
    let status = command.arg(what).stdin(Stdio::null()).status();
    if let Err(error) = status {
        eprintln!("rg-front: {}: {error}", tool.display());
    }
    look(state).volume
}
