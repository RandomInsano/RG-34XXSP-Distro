//! The commands `test.py` gives in place of buttons, one per line: `key A`, `hold UP 500`, `wait 200`, `settle` or
//! `shot NAME`. Times are in milliseconds.

use std::fmt;
use std::fs::File;
use std::io::{self, Read, stdin};
use std::os::fd::AsFd;
use std::str::FromStr;
use std::time::Duration;

use crate::draw::SCREEN_WIDTH;
use crate::draw::canvas::Canvas;
use crate::draw::picture::Picture;
use crate::files;
use crate::key::Key;
use crate::levels::{Dial, Level};
use crate::limits::{SCREENSHOT_NAME_MAX_LENGTH, SCRIPT_LINE_MAX_LENGTH, SCRIPT_MAX_DURATION};
use crate::setup::Setup;

/// One line of a test script.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    /// Press a button and let go.
    Press(Key),
    /// Keep a button down for a while.
    Hold(Key, Duration),
    /// Do nothing for a while.
    Wait(Duration),
    /// Wait until nothing goes on in the background.
    Settle,
    /// Save a picture of the screen.
    TakeScreenshot(ScreenshotName),
}

/// What the buttons for the volume do in a script. It has no speakers, so the volume is always the same before.
#[must_use]
pub fn turned(key: Key) -> Option<Level> {
    let dial = Dial::Sound;
    let step = dial.turned(VOLUME, key.turn()?);
    Some(Level { dial, step })
}

const VOLUME: u8 = 7;

/// The name of a picture: letters, digits and dashes only, so that it always stays in its folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScreenshotName(String);

impl ScreenshotName {
    /// The name, without a folder or ending.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Why a line is not a command.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScriptError {
    /// The first word is not a command.
    UnknownCommand,
    /// There is no such button.
    UnknownKey,
    /// The time is not a whole number, or is over [`SCRIPT_MAX_DURATION`].
    BadDuration,
    /// The name is empty, over [`SCREENSHOT_NAME_MAX_LENGTH`], or has other characters than allowed.
    BadScreenshotName,
}

impl fmt::Display for ScriptError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::UnknownCommand => "a line starts with key, hold, wait, settle or shot",
            Self::UnknownKey => "there is no button with this name",
            Self::BadDuration => "a time is a whole number of milliseconds, up to a minute",
            Self::BadScreenshotName => "a picture's name has letters, digits and dashes only",
        })
    }
}

impl std::error::Error for ScriptError {}

impl FromStr for Command {
    type Err = ScriptError;

    fn from_str(line: &str) -> Result<Self, Self::Err> {
        if line == "settle" {
            return Ok(Self::Settle);
        }
        let (command, argument) = line.split_once(' ').ok_or(ScriptError::UnknownCommand)?;
        match command {
            "key" => Ok(Self::Press(parse_key(argument)?)),
            "hold" => {
                let (key, time) = argument.split_once(' ').ok_or(ScriptError::BadDuration)?;
                Ok(Self::Hold(parse_key(key)?, parse_duration(time)?))
            }
            "wait" => Ok(Self::Wait(parse_duration(argument)?)),
            "shot" => Ok(Self::TakeScreenshot(argument.parse()?)),
            _ => Err(ScriptError::UnknownCommand),
        }
    }
}

impl FromStr for ScreenshotName {
    type Err = ScriptError;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let length_fits = (1..=SCREENSHOT_NAME_MAX_LENGTH).contains(&text.len());
        let is_plain = text
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-');
        if length_fits && is_plain {
            Ok(Self(text.to_owned()))
        } else {
            Err(ScriptError::BadScreenshotName)
        }
    }
}

fn parse_key(text: &str) -> Result<Key, ScriptError> {
    text.parse().map_err(|_| ScriptError::UnknownKey)
}

fn parse_duration(text: &str) -> Result<Duration, ScriptError> {
    let milliseconds = text.parse().map_err(|_| ScriptError::BadDuration)?;
    let duration = Duration::from_millis(milliseconds);
    if duration > SCRIPT_MAX_DURATION {
        return Err(ScriptError::BadDuration);
    }
    Ok(duration)
}

/// The commands on standard input. Never reads further than the end of a line: the rest may be for the program that
/// plays a game, which shares it.
#[derive(Debug)]
pub struct Commands(File);

impl Commands {
    /// Reads commands from standard input.
    ///
    /// # Errors
    ///
    /// When there is none.
    pub fn from_standard_input() -> io::Result<Self> {
        Ok(Self(stdin().as_fd().try_clone_to_owned()?.into()))
    }

    fn line(&mut self) -> io::Result<String> {
        let mut line = Vec::new();
        let mut byte = [0];
        while self.0.read(&mut byte)? == 1 && byte != *b"\n" {
            line.extend(byte);
            if line.len() > SCRIPT_LINE_MAX_LENGTH {
                return Err(io::ErrorKind::InvalidData.into());
            }
        }
        Ok(String::from_utf8_lossy(&line).into_owned())
    }
}

impl Iterator for Commands {
    type Item = io::Result<Command>;

    /// An empty line ends the script, like the end of the input.
    fn next(&mut self) -> Option<Self::Item> {
        match self.line() {
            Ok(line) if line.is_empty() => None,
            Ok(line) => Some(line.parse().map_err(io::Error::other)),
            Err(error) => Some(Err(error)),
        }
    }
}

/// Saves what a canvas shows as a PNG file in the folder for screenshots.
///
/// # Errors
///
/// When there is no such folder, or the file cannot be written.
pub fn save_screenshot(setup: &Setup, name: &ScreenshotName, canvas: &Canvas) -> io::Result<()> {
    let folder = setup.shots.as_ref().ok_or(io::ErrorKind::NotFound)?;
    let picture = Picture::new(SCREEN_WIDTH, canvas.pixels().to_vec());
    let picture = picture.ok_or(io::ErrorKind::InvalidData)?;
    files::replace(&folder.join(format!("{}.png", name.as_str())), |file| {
        picture.write_png(file)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_command_is_read() {
        let half_a_second = Duration::from_millis(500);
        assert_eq!("key MENU".parse(), Ok(Command::Press(Key::Menu)));
        assert_eq!("settle".parse(), Ok(Command::Settle));
        assert_eq!(
            "hold UP 500".parse(),
            Ok(Command::Hold(Key::Up, half_a_second))
        );
        assert_eq!("wait 500".parse(), Ok(Command::Wait(half_a_second)));
        let Ok(Command::TakeScreenshot(name)) = "shot 01-home".parse() else {
            panic!("not read as a screenshot");
        };
        assert_eq!(name.as_str(), "01-home");
    }

    #[test]
    fn unknown_commands_and_buttons_are_refused() {
        assert_eq!("".parse::<Command>(), Err(ScriptError::UnknownCommand));
        assert_eq!(
            "jump A".parse::<Command>(),
            Err(ScriptError::UnknownCommand)
        );
        assert_eq!("key Z".parse::<Command>(), Err(ScriptError::UnknownKey));
    }

    #[test]
    fn times_are_whole_and_at_most_a_minute() {
        assert!("wait 60000".parse::<Command>().is_ok());
        for line in ["wait 60001", "wait -1", "wait 1.5", "wait ", "hold A"] {
            assert_eq!(
                line.parse::<Command>(),
                Err(ScriptError::BadDuration),
                "{line}"
            );
        }
    }

    #[test]
    fn a_screenshot_cannot_leave_its_folder() {
        let too_long = "a".repeat(SCREENSHOT_NAME_MAX_LENGTH + 1);
        for name in ["", "../home", "a/b", "a.png", &too_long] {
            let line = format!("shot {name}");
            assert_eq!(
                line.parse::<Command>(),
                Err(ScriptError::BadScreenshotName),
                "{line}"
            );
        }
    }
}
