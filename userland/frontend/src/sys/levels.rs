//! The volume and the brightness, on a thread of their own: setting the volume takes another program.

use std::io;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::mpsc::{Sender, channel};
use std::thread;

use super::{backlight, links};
use crate::levels::{Dial, Level, Turn};

/// The speakers hang off the line output.
const VOLUME: [&str; 2] = ["mixer", "Line Out Playback Volume"];
const LOUDEST: u32 = 31;

/// Turns dials as it is told. `tell` hears where they stand after that. `bluetooth` is the program for that, and the file
/// that says how things are there.
pub fn start(
    bluetooth: (PathBuf, PathBuf),
    tell: impl Fn(Level) + Send + 'static,
) -> Sender<(Dial, Turn)> {
    let (turns, received) = channel();
    thread::spawn(move || {
        let (tool, state) = bluetooth;
        while let Ok((dial, turn)) = received.recv() {
            let headphones = match dial {
                Dial::Sound => links::turn_volume(&tool, &state, turn),
                Dial::Headphones | Dial::Light => None,
            };
            if let Some(step) = headphones {
                tell(Level {
                    dial: Dial::Headphones,
                    step,
                });
                continue;
            }
            match turned(dial, turn) {
                Ok(step) => tell(Level { dial, step }),
                Err(error) => eprintln!("rg-front: {dial:?}: {error}"),
            }
        }
    });
    turns
}

fn turned(dial: Dial, turn: Turn) -> io::Result<u8> {
    match dial {
        Dial::Light => {
            let step = dial.turned(backlight::step()?, turn);
            backlight::set_step(step)?;
            Ok(step)
        }
        Dial::Sound | Dial::Headphones => {
            let now = mixer(None)?;
            let now = now.trim().parse().map_err(io::Error::other)?;
            let step = dial.turned(dial.step(now, LOUDEST), turn);
            mixer(Some(dial.value(step, LOUDEST)))?;
            Ok(step)
        }
    }
}

/// Reads the volume, or sets it.
fn mixer(value: Option<u32>) -> io::Result<String> {
    let mut command = Command::new("rgctl");
    command.args(VOLUME).stdin(Stdio::null());
    command.args(value.map(|value| value.to_string()));
    let output = command.output()?;
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    } else {
        Err(io::Error::other(output.status.to_string()))
    }
}
